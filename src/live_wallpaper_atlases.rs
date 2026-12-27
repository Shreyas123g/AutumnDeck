//! Interactive Live Wallpaper Atlases, Click-to-Inspect Overlay Cards & Direct2D Scene Bakers.
//!
//! Powers crisp high-resolution GPU textures (`scene_art_srv`, `scene_mask_srv`, `overlay_srv`)
//! for AutumnDeck's interactive reference worlds and illustrated depth dioramas with zero bloat:
//! - Full 118-element Interactive Periodic Table + click-to-inspect Bohr shell card (`Os 76` etc.)
//! - Interactive Solar System Orrery + 8-planet vintage blueprint inspection cards
//! - Interactive Constellation Star Atlas + 8 constellation detail cards
//! - Live Night-Side Earth Globe equirectangular continent/city-light map + 12 live-time city cards
//! - Illustrated Direct2D/Pixel scenes (`IsometricCozyDesk`, `PixelNeonAlley`, `StorybookTreehouse`,
//!   `NoirRooftopSearchlight`, `KyotoLanternShadowbox`, `SkeletonHorologyCalibre`)

use std::ffi::c_void;

use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1RenderTarget,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_LIGHT,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::System::SystemInformation::GetSystemTime;
use windows_numerics::Vector2;

use crate::config::LiveWallpaperTheme;

// ============================================================================
// 1. Complete 118-Element Periodic Table Dataset (Offline, Exact Bohr Shells)
// ============================================================================

#[derive(Clone, Copy)]
pub struct PeriodicElement {
    pub z: u8,
    pub sym: &'static str,
    pub name: &'static str,
    pub mass: &'static str,
    pub col: u8, // 0..17
    pub row: u8, // 0..6 main table, 7..8 lanthanoids/actinoids
    pub cat: u8, // 0..9 category index
    pub shells: &'static [u8],
}

pub const PERIODIC_CATEGORIES: [(&str, u32); 10] = [
    ("Alkali Metals", 0xF5A842),
    ("Alkaline Earth Metals", 0xE6DC48),
    ("Lanthanoids", 0xE4789E),
    ("Actinoids", 0xC678DD),
    ("Transition Metals", 0xEE7E66),
    ("Post-Transition Metals", 0x4FC3F7),
    ("Metalloids", 0x3BD6B5),
    ("Other Nonmetals", 0x4EE86E),
    ("Noble Gases", 0x628CF8),
    ("Unknown", 0xB8C0CC),
];

// Category IDs:
// 0=Alkali, 1=AlkalineEarth, 2=Lanthanoid, 3=Actinoid, 4=Transition,
// 5=PostTransition, 6=Metalloid, 7=Nonmetal, 8=NobleGas, 9=Unknown
pub const ELEMENTS_118: [PeriodicElement; 118] = [
    PeriodicElement { z: 1, sym: "H", name: "Hydrogen", mass: "1.008", col: 0, row: 0, cat: 7, shells: &[1] },
    PeriodicElement { z: 2, sym: "He", name: "Helium", mass: "4.0026", col: 17, row: 0, cat: 8, shells: &[2] },
    PeriodicElement { z: 3, sym: "Li", name: "Lithium", mass: "6.94", col: 0, row: 1, cat: 0, shells: &[2, 1] },
    PeriodicElement { z: 4, sym: "Be", name: "Beryllium", mass: "9.0122", col: 1, row: 1, cat: 1, shells: &[2, 2] },
    PeriodicElement { z: 5, sym: "B", name: "Boron", mass: "10.81", col: 12, row: 1, cat: 6, shells: &[2, 3] },
    PeriodicElement { z: 6, sym: "C", name: "Carbon", mass: "12.011", col: 13, row: 1, cat: 7, shells: &[2, 4] },
    PeriodicElement { z: 7, sym: "N", name: "Nitrogen", mass: "14.007", col: 14, row: 1, cat: 7, shells: &[2, 5] },
    PeriodicElement { z: 8, sym: "O", name: "Oxygen", mass: "15.999", col: 15, row: 1, cat: 7, shells: &[2, 6] },
    PeriodicElement { z: 9, sym: "F", name: "Fluorine", mass: "18.998", col: 16, row: 1, cat: 7, shells: &[2, 7] },
    PeriodicElement { z: 10, sym: "Ne", name: "Neon", mass: "20.180", col: 17, row: 1, cat: 8, shells: &[2, 8] },
    PeriodicElement { z: 11, sym: "Na", name: "Sodium", mass: "22.990", col: 0, row: 2, cat: 0, shells: &[2, 8, 1] },
    PeriodicElement { z: 12, sym: "Mg", name: "Magnesium", mass: "24.305", col: 1, row: 2, cat: 1, shells: &[2, 8, 2] },
    PeriodicElement { z: 13, sym: "Al", name: "Aluminium", mass: "26.982", col: 12, row: 2, cat: 5, shells: &[2, 8, 3] },
    PeriodicElement { z: 14, sym: "Si", name: "Silicon", mass: "28.085", col: 13, row: 2, cat: 6, shells: &[2, 8, 4] },
    PeriodicElement { z: 15, sym: "P", name: "Phosphorus", mass: "30.974", col: 14, row: 2, cat: 7, shells: &[2, 8, 5] },
    PeriodicElement { z: 16, sym: "S", name: "Sulfur", mass: "32.06", col: 15, row: 2, cat: 7, shells: &[2, 8, 6] },
    PeriodicElement { z: 17, sym: "Cl", name: "Chlorine", mass: "35.45", col: 16, row: 2, cat: 7, shells: &[2, 8, 7] },
    PeriodicElement { z: 18, sym: "Ar", name: "Argon", mass: "39.948", col: 17, row: 2, cat: 8, shells: &[2, 8, 8] },
    PeriodicElement { z: 19, sym: "K", name: "Potassium", mass: "39.098", col: 0, row: 3, cat: 0, shells: &[2, 8, 8, 1] },
    PeriodicElement { z: 20, sym: "Ca", name: "Calcium", mass: "40.078", col: 1, row: 3, cat: 1, shells: &[2, 8, 8, 2] },
    PeriodicElement { z: 21, sym: "Sc", name: "Scandium", mass: "44.956", col: 2, row: 3, cat: 4, shells: &[2, 8, 9, 2] },
    PeriodicElement { z: 22, sym: "Ti", name: "Titanium", mass: "47.867", col: 3, row: 3, cat: 4, shells: &[2, 8, 10, 2] },
    PeriodicElement { z: 23, sym: "V", name: "Vanadium", mass: "50.942", col: 4, row: 3, cat: 4, shells: &[2, 8, 11, 2] },
    PeriodicElement { z: 24, sym: "Cr", name: "Chromium", mass: "51.996", col: 5, row: 3, cat: 4, shells: &[2, 8, 13, 1] },
    PeriodicElement { z: 25, sym: "Mn", name: "Manganese", mass: "54.938", col: 6, row: 3, cat: 4, shells: &[2, 8, 13, 2] },
    PeriodicElement { z: 26, sym: "Fe", name: "Iron", mass: "55.845", col: 7, row: 3, cat: 4, shells: &[2, 8, 14, 2] },
    PeriodicElement { z: 27, sym: "Co", name: "Cobalt", mass: "58.933", col: 8, row: 3, cat: 4, shells: &[2, 8, 15, 2] },
    PeriodicElement { z: 28, sym: "Ni", name: "Nickel", mass: "58.693", col: 9, row: 3, cat: 4, shells: &[2, 8, 16, 2] },
    PeriodicElement { z: 29, sym: "Cu", name: "Copper", mass: "63.546", col: 10, row: 3, cat: 4, shells: &[2, 8, 18, 1] },
    PeriodicElement { z: 30, sym: "Zn", name: "Zinc", mass: "65.38", col: 11, row: 3, cat: 4, shells: &[2, 8, 18, 2] },
    PeriodicElement { z: 31, sym: "Ga", name: "Gallium", mass: "69.723", col: 12, row: 3, cat: 5, shells: &[2, 8, 18, 3] },
    PeriodicElement { z: 32, sym: "Ge", name: "Germanium", mass: "72.630", col: 13, row: 3, cat: 6, shells: &[2, 8, 18, 4] },
    PeriodicElement { z: 33, sym: "As", name: "Arsenic", mass: "74.922", col: 14, row: 3, cat: 6, shells: &[2, 8, 18, 5] },
    PeriodicElement { z: 34, sym: "Se", name: "Selenium", mass: "78.971", col: 15, row: 3, cat: 7, shells: &[2, 8, 18, 6] },
    PeriodicElement { z: 35, sym: "Br", name: "Bromine", mass: "79.904", col: 16, row: 3, cat: 7, shells: &[2, 8, 18, 7] },
    PeriodicElement { z: 36, sym: "Kr", name: "Krypton", mass: "83.798", col: 17, row: 3, cat: 8, shells: &[2, 8, 18, 8] },
    PeriodicElement { z: 37, sym: "Rb", name: "Rubidium", mass: "85.468", col: 0, row: 4, cat: 0, shells: &[2, 8, 18, 8, 1] },
    PeriodicElement { z: 38, sym: "Sr", name: "Strontium", mass: "87.62", col: 1, row: 4, cat: 1, shells: &[2, 8, 18, 8, 2] },
    PeriodicElement { z: 39, sym: "Y", name: "Yttrium", mass: "88.906", col: 2, row: 4, cat: 4, shells: &[2, 8, 18, 9, 2] },
    PeriodicElement { z: 40, sym: "Zr", name: "Zirconium", mass: "91.224", col: 3, row: 4, cat: 4, shells: &[2, 8, 18, 10, 2] },
    PeriodicElement { z: 41, sym: "Nb", name: "Niobium", mass: "92.906", col: 4, row: 4, cat: 4, shells: &[2, 8, 18, 12, 1] },
    PeriodicElement { z: 42, sym: "Mo", name: "Molybdenum", mass: "95.95", col: 5, row: 4, cat: 4, shells: &[2, 8, 18, 13, 1] },
    PeriodicElement { z: 43, sym: "Tc", name: "Technetium", mass: "(98)", col: 6, row: 4, cat: 4, shells: &[2, 8, 18, 13, 2] },
    PeriodicElement { z: 44, sym: "Ru", name: "Ruthenium", mass: "101.07", col: 7, row: 4, cat: 4, shells: &[2, 8, 18, 15, 1] },
    PeriodicElement { z: 45, sym: "Rh", name: "Rhodium", mass: "102.91", col: 8, row: 4, cat: 4, shells: &[2, 8, 18, 16, 1] },
    PeriodicElement { z: 46, sym: "Pd", name: "Palladium", mass: "106.42", col: 9, row: 4, cat: 4, shells: &[2, 8, 18, 18] },
    PeriodicElement { z: 47, sym: "Ag", name: "Silver", mass: "107.87", col: 10, row: 4, cat: 4, shells: &[2, 8, 18, 18, 1] },
    PeriodicElement { z: 48, sym: "Cd", name: "Cadmium", mass: "112.41", col: 11, row: 4, cat: 4, shells: &[2, 8, 18, 18, 2] },
    PeriodicElement { z: 49, sym: "In", name: "Indium", mass: "114.82", col: 12, row: 4, cat: 5, shells: &[2, 8, 18, 18, 3] },
    PeriodicElement { z: 50, sym: "Sn", name: "Tin", mass: "118.71", col: 13, row: 4, cat: 5, shells: &[2, 8, 18, 18, 4] },
    PeriodicElement { z: 51, sym: "Sb", name: "Antimony", mass: "121.76", col: 14, row: 4, cat: 6, shells: &[2, 8, 18, 18, 5] },
    PeriodicElement { z: 52, sym: "Te", name: "Tellurium", mass: "127.60", col: 15, row: 4, cat: 6, shells: &[2, 8, 18, 18, 6] },
    PeriodicElement { z: 53, sym: "I", name: "Iodine", mass: "126.90", col: 16, row: 4, cat: 7, shells: &[2, 8, 18, 18, 7] },
    PeriodicElement { z: 54, sym: "Xe", name: "Xenon", mass: "131.29", col: 17, row: 4, cat: 8, shells: &[2, 8, 18, 18, 8] },
    PeriodicElement { z: 55, sym: "Cs", name: "Caesium", mass: "132.91", col: 0, row: 5, cat: 0, shells: &[2, 8, 18, 18, 8, 1] },
    PeriodicElement { z: 56, sym: "Ba", name: "Barium", mass: "137.33", col: 1, row: 5, cat: 1, shells: &[2, 8, 18, 18, 8, 2] },
    PeriodicElement { z: 57, sym: "La", name: "Lanthanum", mass: "138.91", col: 3, row: 7, cat: 2, shells: &[2, 8, 18, 18, 9, 2] },
    PeriodicElement { z: 58, sym: "Ce", name: "Cerium", mass: "140.12", col: 4, row: 7, cat: 2, shells: &[2, 8, 18, 19, 9, 2] },
    PeriodicElement { z: 59, sym: "Pr", name: "Praseodymium", mass: "140.91", col: 5, row: 7, cat: 2, shells: &[2, 8, 18, 21, 8, 2] },
    PeriodicElement { z: 60, sym: "Nd", name: "Neodymium", mass: "144.24", col: 6, row: 7, cat: 2, shells: &[2, 8, 18, 22, 8, 2] },
    PeriodicElement { z: 61, sym: "Pm", name: "Promethium", mass: "(145)", col: 7, row: 7, cat: 2, shells: &[2, 8, 18, 23, 8, 2] },
    PeriodicElement { z: 62, sym: "Sm", name: "Samarium", mass: "150.36", col: 8, row: 7, cat: 2, shells: &[2, 8, 18, 24, 8, 2] },
    PeriodicElement { z: 63, sym: "Eu", name: "Europium", mass: "151.96", col: 9, row: 7, cat: 2, shells: &[2, 8, 18, 25, 8, 2] },
    PeriodicElement { z: 64, sym: "Gd", name: "Gadolinium", mass: "157.25", col: 10, row: 7, cat: 2, shells: &[2, 8, 18, 25, 9, 2] },
    PeriodicElement { z: 65, sym: "Tb", name: "Terbium", mass: "158.93", col: 11, row: 7, cat: 2, shells: &[2, 8, 18, 27, 8, 2] },
    PeriodicElement { z: 66, sym: "Dy", name: "Dysprosium", mass: "162.50", col: 12, row: 7, cat: 2, shells: &[2, 8, 18, 28, 8, 2] },
    PeriodicElement { z: 67, sym: "Ho", name: "Holmium", mass: "164.93", col: 13, row: 7, cat: 2, shells: &[2, 8, 18, 29, 8, 2] },
    PeriodicElement { z: 68, sym: "Er", name: "Erbium", mass: "167.26", col: 14, row: 7, cat: 2, shells: &[2, 8, 18, 30, 8, 2] },
    PeriodicElement { z: 69, sym: "Tm", name: "Thulium", mass: "168.93", col: 15, row: 7, cat: 2, shells: &[2, 8, 18, 31, 8, 2] },
    PeriodicElement { z: 70, sym: "Yb", name: "Ytterbium", mass: "173.05", col: 16, row: 7, cat: 2, shells: &[2, 8, 18, 32, 8, 2] },
    PeriodicElement { z: 71, sym: "Lu", name: "Lutetium", mass: "174.97", col: 17, row: 7, cat: 2, shells: &[2, 8, 18, 32, 9, 2] },
    PeriodicElement { z: 72, sym: "Hf", name: "Hafnium", mass: "178.49", col: 3, row: 5, cat: 4, shells: &[2, 8, 18, 32, 10, 2] },
    PeriodicElement { z: 73, sym: "Ta", name: "Tantalum", mass: "180.95", col: 4, row: 5, cat: 4, shells: &[2, 8, 18, 32, 11, 2] },
    PeriodicElement { z: 74, sym: "W", name: "Tungsten", mass: "183.84", col: 5, row: 5, cat: 4, shells: &[2, 8, 18, 32, 12, 2] },
    PeriodicElement { z: 75, sym: "Re", name: "Rhenium", mass: "186.21", col: 6, row: 5, cat: 4, shells: &[2, 8, 18, 32, 13, 2] },
    PeriodicElement { z: 76, sym: "Os", name: "Osmium", mass: "190.23", col: 7, row: 5, cat: 4, shells: &[2, 8, 18, 32, 14, 2] },
    PeriodicElement { z: 77, sym: "Ir", name: "Iridium", mass: "192.22", col: 8, row: 5, cat: 4, shells: &[2, 8, 18, 32, 15, 2] },
    PeriodicElement { z: 78, sym: "Pt", name: "Platinum", mass: "195.08", col: 9, row: 5, cat: 4, shells: &[2, 8, 18, 32, 17, 1] },
    PeriodicElement { z: 79, sym: "Au", name: "Gold", mass: "196.97", col: 10, row: 5, cat: 4, shells: &[2, 8, 18, 32, 18, 1] },
    PeriodicElement { z: 80, sym: "Hg", name: "Mercury", mass: "200.59", col: 11, row: 5, cat: 4, shells: &[2, 8, 18, 32, 18, 2] },
    PeriodicElement { z: 81, sym: "Tl", name: "Thallium", mass: "204.38", col: 12, row: 5, cat: 5, shells: &[2, 8, 18, 32, 18, 3] },
    PeriodicElement { z: 82, sym: "Pb", name: "Lead", mass: "207.2", col: 13, row: 5, cat: 5, shells: &[2, 8, 18, 32, 18, 4] },
    PeriodicElement { z: 83, sym: "Bi", name: "Bismuth", mass: "208.98", col: 14, row: 5, cat: 5, shells: &[2, 8, 18, 32, 18, 5] },
    PeriodicElement { z: 84, sym: "Po", name: "Polonium", mass: "(209)", col: 15, row: 5, cat: 5, shells: &[2, 8, 18, 32, 18, 6] },
    PeriodicElement { z: 85, sym: "At", name: "Astatine", mass: "(210)", col: 16, row: 5, cat: 6, shells: &[2, 8, 18, 32, 18, 7] },
    PeriodicElement { z: 86, sym: "Rn", name: "Radon", mass: "(222)", col: 17, row: 5, cat: 8, shells: &[2, 8, 18, 32, 18, 8] },
    PeriodicElement { z: 87, sym: "Fr", name: "Francium", mass: "(223)", col: 0, row: 6, cat: 0, shells: &[2, 8, 18, 32, 18, 8, 1] },
    PeriodicElement { z: 88, sym: "Ra", name: "Radium", mass: "(226)", col: 1, row: 6, cat: 1, shells: &[2, 8, 18, 32, 18, 8, 2] },
    PeriodicElement { z: 89, sym: "Ac", name: "Actinium", mass: "(227)", col: 3, row: 8, cat: 3, shells: &[2, 8, 18, 32, 18, 9, 2] },
    PeriodicElement { z: 90, sym: "Th", name: "Thorium", mass: "232.04", col: 4, row: 8, cat: 3, shells: &[2, 8, 18, 32, 18, 10, 2] },
    PeriodicElement { z: 91, sym: "Pa", name: "Protactinium", mass: "231.04", col: 5, row: 8, cat: 3, shells: &[2, 8, 18, 32, 20, 9, 2] },
    PeriodicElement { z: 92, sym: "U", name: "Uranium", mass: "238.03", col: 6, row: 8, cat: 3, shells: &[2, 8, 18, 32, 21, 9, 2] },
    PeriodicElement { z: 93, sym: "Np", name: "Neptunium", mass: "(237)", col: 7, row: 8, cat: 3, shells: &[2, 8, 18, 32, 22, 9, 2] },
    PeriodicElement { z: 94, sym: "Pu", name: "Plutonium", mass: "(244)", col: 8, row: 8, cat: 3, shells: &[2, 8, 18, 32, 24, 8, 2] },
    PeriodicElement { z: 95, sym: "Am", name: "Americium", mass: "(243)", col: 9, row: 8, cat: 3, shells: &[2, 8, 18, 32, 25, 8, 2] },
    PeriodicElement { z: 96, sym: "Cm", name: "Curium", mass: "(247)", col: 10, row: 8, cat: 3, shells: &[2, 8, 18, 32, 25, 9, 2] },
    PeriodicElement { z: 97, sym: "Bk", name: "Berkelium", mass: "(247)", col: 11, row: 8, cat: 3, shells: &[2, 8, 18, 32, 27, 8, 2] },
    PeriodicElement { z: 98, sym: "Cf", name: "Californium", mass: "(251)", col: 12, row: 8, cat: 3, shells: &[2, 8, 18, 32, 28, 8, 2] },
    PeriodicElement { z: 99, sym: "Es", name: "Einsteinium", mass: "(252)", col: 13, row: 8, cat: 3, shells: &[2, 8, 18, 32, 29, 8, 2] },
    PeriodicElement { z: 100, sym: "Fm", name: "Fermium", mass: "(257)", col: 14, row: 8, cat: 3, shells: &[2, 8, 18, 32, 30, 8, 2] },
    PeriodicElement { z: 101, sym: "Md", name: "Mendelevium", mass: "(258)", col: 15, row: 8, cat: 3, shells: &[2, 8, 18, 32, 31, 8, 2] },
    PeriodicElement { z: 102, sym: "No", name: "Nobelium", mass: "(259)", col: 16, row: 8, cat: 3, shells: &[2, 8, 18, 32, 32, 8, 2] },
    PeriodicElement { z: 103, sym: "Lr", name: "Lawrencium", mass: "(266)", col: 17, row: 8, cat: 3, shells: &[2, 8, 18, 32, 32, 8, 3] },
    PeriodicElement { z: 104, sym: "Rf", name: "Rutherfordium", mass: "(267)", col: 3, row: 6, cat: 4, shells: &[2, 8, 18, 32, 32, 10, 2] },
    PeriodicElement { z: 105, sym: "Db", name: "Dubnium", mass: "(268)", col: 4, row: 6, cat: 4, shells: &[2, 8, 18, 32, 32, 11, 2] },
    PeriodicElement { z: 106, sym: "Sg", name: "Seaborgium", mass: "(269)", col: 5, row: 6, cat: 4, shells: &[2, 8, 18, 32, 32, 12, 2] },
    PeriodicElement { z: 107, sym: "Bh", name: "Bohrium", mass: "(270)", col: 6, row: 6, cat: 4, shells: &[2, 8, 18, 32, 32, 13, 2] },
    PeriodicElement { z: 108, sym: "Hs", name: "Hassium", mass: "(277)", col: 7, row: 6, cat: 4, shells: &[2, 8, 18, 32, 32, 14, 2] },
    PeriodicElement { z: 109, sym: "Mt", name: "Meitnerium", mass: "(278)", col: 8, row: 6, cat: 9, shells: &[2, 8, 18, 32, 32, 15, 2] },
    PeriodicElement { z: 110, sym: "Ds", name: "Darmstadtium", mass: "(281)", col: 9, row: 6, cat: 9, shells: &[2, 8, 18, 32, 32, 17, 1] },
    PeriodicElement { z: 111, sym: "Rg", name: "Roentgenium", mass: "(282)", col: 10, row: 6, cat: 9, shells: &[2, 8, 18, 32, 32, 18, 1] },
    PeriodicElement { z: 112, sym: "Cn", name: "Copernicium", mass: "(285)", col: 11, row: 6, cat: 4, shells: &[2, 8, 18, 32, 32, 18, 2] },
    PeriodicElement { z: 113, sym: "Nh", name: "Nihonium", mass: "(286)", col: 12, row: 6, cat: 9, shells: &[2, 8, 18, 32, 32, 18, 3] },
    PeriodicElement { z: 114, sym: "Fl", name: "Flerovium", mass: "(289)", col: 13, row: 6, cat: 5, shells: &[2, 8, 18, 32, 32, 18, 4] },
    PeriodicElement { z: 115, sym: "Mc", name: "Moscovium", mass: "(290)", col: 14, row: 6, cat: 9, shells: &[2, 8, 18, 32, 32, 18, 5] },
    PeriodicElement { z: 116, sym: "Lv", name: "Livermorium", mass: "(293)", col: 15, row: 6, cat: 9, shells: &[2, 8, 18, 32, 32, 18, 6] },
    PeriodicElement { z: 117, sym: "Ts", name: "Tennessine", mass: "(294)", col: 16, row: 6, cat: 9, shells: &[2, 8, 18, 32, 32, 18, 7] },
    PeriodicElement { z: 118, sym: "Og", name: "Oganesson", mass: "(294)", col: 17, row: 6, cat: 9, shells: &[2, 8, 18, 32, 32, 18, 8] },
];

// Normalized Periodic Table grid bounds (shared cleanly between D2D baker, hit-test & HLSL shader!)
pub const PT_LEFT: f32 = 0.068;
pub const PT_RIGHT: f32 = 0.932;
pub const PT_TOP: f32 = 0.088;
pub const PT_CELL_W: f32 = (PT_RIGHT - PT_LEFT) / 18.0;
pub const PT_CELL_H: f32 = 0.080;
pub const PT_FBLOCK_GAP: f32 = 0.042;

const PT_LEGEND_WEIGHTS: [f32; 10] = [1.05, 1.48, 0.92, 0.82, 1.25, 1.56, 0.86, 1.22, 0.96, 0.78];

#[inline]
pub fn pt_cell_rect_uv(col: u8, row: u8) -> (f32, f32, f32, f32) {
    let x0 = PT_LEFT + (col as f32) * PT_CELL_W;
    let y0 = PT_TOP + (row as f32) * PT_CELL_H + if row >= 7 { PT_FBLOCK_GAP } else { 0.0 };
    (x0, y0, x0 + PT_CELL_W, y0 + PT_CELL_H)
}

// ============================================================================
// 2. Solar System Orrery, Constellations & World Cities Datasets
// ============================================================================

#[derive(Clone, Copy)]
pub struct PlanetSpec {
    pub name: &'static str,
    pub kind: &'static str,
    pub speed: f32, // radians/sec at 1.0x speed
    pub phase0: f32,
    pub diam: &'static str,
    pub moons: &'static str,
    pub period: &'static str,
    pub color: u32,
    pub has_rings: bool,
}

pub const PLANETS_8: [PlanetSpec; 8] = [
    PlanetSpec { name: "Mercury", kind: "Terrestrial Planet", speed: 0.48, phase0: 0.4, diam: "4,879 km", moons: "0 Moons", period: "88 days", color: 0xC6B8A4, has_rings: false },
    PlanetSpec { name: "Venus", kind: "Terrestrial Planet", speed: 0.34, phase0: 1.9, diam: "12,104 km", moons: "0 Moons", period: "225 days", color: 0xE8C486, has_rings: false },
    PlanetSpec { name: "Earth", kind: "Oceanic World", speed: 0.25, phase0: 3.1, diam: "12,742 km", moons: "1 Moon", period: "365.2 days", color: 0x56B8FF, has_rings: false },
    PlanetSpec { name: "Mars", kind: "Red Desert Planet", speed: 0.19, phase0: 4.5, diam: "6,779 km", moons: "2 Moons", period: "687 days", color: 0xE86C4A, has_rings: false },
    PlanetSpec { name: "Jupiter", kind: "Gas Giant", speed: 0.13, phase0: 0.9, diam: "139,820 km", moons: "95 Moons", period: "11.9 years", color: 0xDFAA72, has_rings: false },
    PlanetSpec { name: "Saturn", kind: "Ringed Gas Giant", speed: 0.095, phase0: 2.5, diam: "116,460 km", moons: "146 Moons", period: "29.5 years", color: 0xECD092, has_rings: true },
    PlanetSpec { name: "Uranus", kind: "Ice Giant", speed: 0.068, phase0: 4.1, diam: "50,724 km", moons: "28 Moons", period: "84 years", color: 0x7CE4EE, has_rings: true },
    PlanetSpec { name: "Neptune", kind: "Ice Giant", speed: 0.050, phase0: 5.5, diam: "49,244 km", moons: "16 Moons", period: "165 years", color: 0x5282FF, has_rings: false },
];

// ============================================================================
// 3. 3D Solar Projection + Interactive State & Desktop Click Hit-Testing
// ============================================================================

pub const SOLAR_3D_ORBIT_R: [f32; 8] = [0.22, 0.31, 0.42, 0.53, 0.68, 0.85, 1.00, 1.13];
pub const SOLAR_3D_INC: [f32; 8] = [0.06, 0.03, 0.00, 0.03, 0.02, 0.04, 0.015, 0.03];

/// Exact 3D Tilted Perspective Solar System projection matching `HLSL_SOLAR_ORRERY`!
/// Returns `(screen_u, screen_v, cam_depth_z)`.
pub fn solar_planet_screen_uv(
    planet_idx: usize,
    elapsed_sec: f32,
    aspect: f32,
    cursor: (f32, f32, f32, f32),
) -> (f32, f32, f32) {
    let i = planet_idx.min(PLANETS_8.len() - 1);
    let pl = &PLANETS_8[i];
    let a = aspect.max(0.5);
    let mouse_w = cursor.2.clamp(0.0, 1.0);
    let yaw = (cursor.0 - 0.5) * 2.20 * mouse_w + cursor.3 * 0.70;
    let pitch = (0.56 + (cursor.1 - 0.5) * 0.76 * mouse_w).clamp(0.12, 1.38);
    let cam_dist = 2.55f32;
    let fov_s = 0.88f32;

    let ang = pl.phase0 + elapsed_sec * pl.speed + yaw;
    let r = SOLAR_3D_ORBIT_R[i];
    let inc = SOLAR_3D_INC[i];
    let wx = r * ang.cos();
    let wy = r * ang.sin() * inc.sin();
    let wz = r * ang.sin() * inc.cos();

    let (cp, sp) = (pitch.cos(), pitch.sin());
    let vz = (cam_dist + wz * cp - wy * sp).max(0.4);
    let proj = fov_s / vz;
    let u = 0.5 + (wx * proj) / a;
    let v = 0.5 + (-wz * sp - wy * cp) * proj;
    (u, v, vz)
}

#[derive(Clone, Debug)]
pub struct InteractiveThemeState {
    pub selected_id: Option<u32>,
    pub category_filter: Option<u8>,
    pub focus_uv: (f32, f32),
    pub focus_mix: f32,
    pub desk_lamp_day: bool,
    pub desk_vinyl_on: bool,
    pub overlay_dirty: bool,
    pub last_minute_key: u32,
    // Observable Universe 3D (`LiveWallpaperTheme::ObservableUniverse3D`) continuous logarithmic zoom & HUD state
    pub cosmos_zoom: f32,
    pub cosmos_zoom_target: f32,
    pub cosmos_zoom_vel: f32,
    pub cosmos_tour: bool,
    pub cosmos_tour_dir: f32,
    pub cosmos_tour_pause: f32,
    pub cosmos_scrubbing: bool,
    pub cosmos_hover_id: Option<u32>,
    pub cosmos_hover_uv: (f32, f32),
    pub cosmos_hud_ready: bool,
    pub cosmos_hud_dirty: bool,
    pub cosmos_hud_timer: f32,
    pub cosmos_hud_last_z: f32,
    pub cosmos_hud_last_hover: Option<u32>,
    pub cosmos_hud_last_yaw: f32,
    pub cosmos_hud_last_pitch: f32,
    pub cosmos_hud_last_tour: bool,
    pub cosmos_show_info_hud: bool,
    pub cosmos_show_scale_ruler: bool,
    pub cosmos_hud_last_info: bool,
    pub cosmos_hud_last_ruler: bool,
}

impl Default for InteractiveThemeState {
    fn default() -> Self {
        Self {
            selected_id: None,
            category_filter: None,
            focus_uv: (0.5, 0.5),
            focus_mix: 0.0,
            desk_lamp_day: false,
            desk_vinyl_on: true,
            overlay_dirty: false,
            last_minute_key: 0,
            cosmos_zoom: 0.0,
            cosmos_zoom_target: 0.0,
            cosmos_zoom_vel: 0.0,
            cosmos_tour: false,
            cosmos_tour_dir: 1.0,
            cosmos_tour_pause: 0.0,
            cosmos_scrubbing: false,
            cosmos_hover_id: None,
            cosmos_hover_uv: (0.5, 0.5),
            cosmos_hud_ready: false,
            cosmos_hud_dirty: true,
            cosmos_hud_timer: 1.0,
            cosmos_hud_last_z: -1.0,
            cosmos_hud_last_hover: None,
            cosmos_hud_last_yaw: -99.0,
            cosmos_hud_last_pitch: -99.0,
            cosmos_hud_last_tour: false,
            cosmos_show_info_hud: true,
            cosmos_show_scale_ruler: true,
            cosmos_hud_last_info: true,
            cosmos_hud_last_ruler: true,
        }
    }
}

impl InteractiveThemeState {
    pub fn reset(&mut self) {
        self.selected_id = None;
        self.category_filter = None;
        self.focus_uv = (0.5, 0.5);
        self.focus_mix = 0.0;
        self.desk_lamp_day = false;
        self.desk_vinyl_on = true;
        self.overlay_dirty = true;
        self.cosmos_zoom = 0.0;
        self.cosmos_zoom_target = 0.0;
        self.cosmos_zoom_vel = 0.0;
        self.cosmos_tour = false;
        self.cosmos_tour_dir = 1.0;
        self.cosmos_tour_pause = 0.0;
        self.cosmos_scrubbing = false;
        self.cosmos_hover_id = None;
        self.cosmos_hover_uv = (0.5, 0.5);
        self.cosmos_hud_ready = false;
        self.cosmos_hud_dirty = true;
        self.cosmos_hud_timer = 1.0;
        self.cosmos_hud_last_z = -1.0;
        self.cosmos_hud_last_hover = None;
        self.cosmos_hud_last_yaw = -99.0;
        self.cosmos_hud_last_pitch = -99.0;
        self.cosmos_hud_last_tour = false;
    }

    pub fn step_animation(&mut self, theme: LiveWallpaperTheme, dt: f32) {
        let dt = if dt.is_finite() { dt.clamp(0.0, 0.25) } else { 1.0 / 60.0 };
        if !self.focus_mix.is_finite() {
            self.focus_mix = 0.0;
        }
        let target = if self.selected_id.is_some() { 1.0 } else { 0.0 };
        let k = (1.0 - (-dt * 12.0).exp()).clamp(0.05, 1.0);
        self.focus_mix += (target - self.focus_mix) * k;
        if (self.focus_mix - target).abs() < 0.004 {
            self.focus_mix = target;
        }
        // Keep Live Night-Side Earth city clock fresh every minute while open
        if theme == LiveWallpaperTheme::LiveNightEarthGlobe && self.selected_id.is_some() {
            let st = unsafe { GetSystemTime() };
            let mkey = (st.wHour as u32) * 60 + (st.wMinute as u32);
            if mkey != self.last_minute_key {
                self.last_minute_key = mkey;
                self.overlay_dirty = true;
            }
        }
        // Continuous 20-order-of-magnitude logarithmic zoom spring & Auto-Odyssey Tour for Observable Universe 3D
        if theme == LiveWallpaperTheme::ObservableUniverse3D {
            use crate::live_wallpaper_cosmos::COSMOS_Z_MAX;
            if !self.cosmos_zoom.is_finite() {
                self.cosmos_zoom = 0.0;
            }
            if !self.cosmos_zoom_target.is_finite() {
                self.cosmos_zoom_target = 0.0;
            }
            if self.cosmos_tour && self.selected_id.is_none() && !self.cosmos_scrubbing {
                if self.cosmos_tour_pause > 0.0 {
                    self.cosmos_tour_pause = (self.cosmos_tour_pause - dt).max(0.0);
                } else {
                    self.cosmos_zoom_target += self.cosmos_tour_dir * dt * 0.56;
                    if self.cosmos_zoom_target >= COSMOS_Z_MAX {
                        self.cosmos_zoom_target = COSMOS_Z_MAX;
                        self.cosmos_tour_dir = -1.0;
                        self.cosmos_tour_pause = 3.8;
                    } else if self.cosmos_zoom_target <= 0.0 {
                        self.cosmos_zoom_target = 0.0;
                        self.cosmos_tour_dir = 1.0;
                        self.cosmos_tour_pause = 3.8;
                    }
                }
            }
            self.cosmos_zoom_target = self.cosmos_zoom_target.clamp(0.0, COSMOS_Z_MAX);
            let prev_z = self.cosmos_zoom;
            let zk = (1.0 - (-dt * if self.cosmos_scrubbing { 22.0 } else { 9.0 }).exp()).clamp(0.05, 1.0);
            self.cosmos_zoom = (self.cosmos_zoom + (self.cosmos_zoom_target - self.cosmos_zoom) * zk)
                .clamp(0.0, COSMOS_Z_MAX);
            if (self.cosmos_zoom - self.cosmos_zoom_target).abs() < 0.0008 {
                self.cosmos_zoom = self.cosmos_zoom_target;
            }
            let raw_vel = (self.cosmos_zoom - prev_z) / dt.max(1e-4);
            self.cosmos_zoom_vel = if raw_vel.is_finite() { raw_vel.clamp(-6.0, 6.0) } else { 0.0 };
            self.cosmos_hud_timer += dt;
            if self.selected_id.is_none() && self.focus_mix <= 0.004 && !self.cosmos_hud_ready {
                self.cosmos_hud_dirty = true;
            }
        }
    }

    /// Updates continuous right-edge Scale Ruler drag scrubbing, bare-desktop keyboard zoom (`+`/`-`/`PgUp`/`PgDn`),
    /// and hovered discovery beacon tracking for `ObservableUniverse3D`.
    #[allow(clippy::too_many_arguments)]
    pub fn update_cosmos_input(
        &mut self,
        raw_u: f32,
        raw_v: f32,
        lbtn_down: bool,
        over_desktop: bool,
        inside_mon: bool,
        zoom_in_held: bool,
        zoom_out_held: bool,
        elapsed_sec: f32,
        aspect: f32,
        cursor: (f32, f32, f32, f32),
        dt: f32,
    ) {
        use crate::live_wallpaper_cosmos::{
            cosmos_discovery_screen_uv, cosmos_ruler_v_to_z, COSMOS_DISCOVERIES_48, COSMOS_Z_MAX,
        };
        if !raw_u.is_finite() || !raw_v.is_finite() {
            return;
        }
        let raw_u = raw_u.clamp(0.0, 1.0);
        let raw_v = raw_v.clamp(0.0, 1.0);
        let elapsed_sec = if elapsed_sec.is_finite() { elapsed_sec } else { 0.0 };
        let aspect = if aspect.is_finite() { aspect.clamp(0.5, 6.0) } else { 16.0 / 9.0 };
        let dt = if dt.is_finite() { dt.clamp(0.0, 0.25) } else { 1.0 / 60.0 };
        if self.selected_id.is_some() {
            self.cosmos_scrubbing = false;
            self.cosmos_hover_id = None;
            return;
        }
        // 1. Continuous click-and-drag scrubbing on right-edge Glass Scale Ruler (only when visible!)
        if !self.cosmos_show_scale_ruler {
            self.cosmos_scrubbing = false;
        } else if self.cosmos_scrubbing {
            if !lbtn_down {
                self.cosmos_scrubbing = false;
            } else {
                self.cosmos_zoom_target = cosmos_ruler_v_to_z(raw_v);
            }
        } else if lbtn_down
            && inside_mon
            && over_desktop
            && raw_u >= 0.928
            && (0.12..=0.78).contains(&raw_v)
        {
            self.cosmos_scrubbing = true;
            self.cosmos_tour = false;
            self.cosmos_zoom_target = cosmos_ruler_v_to_z(raw_v);
        }

        // 2. Bare-desktop keyboard zoom (`+`/`PgUp` zooms in toward Earth; `-`/`PgDn` zooms out toward CMB)
        if zoom_in_held && !zoom_out_held {
            self.cosmos_tour = false;
            self.cosmos_zoom_target = (self.cosmos_zoom_target - dt * 2.4).clamp(0.0, COSMOS_Z_MAX);
        } else if zoom_out_held && !zoom_in_held {
            self.cosmos_tour = false;
            self.cosmos_zoom_target = (self.cosmos_zoom_target + dt * 2.4).clamp(0.0, COSMOS_Z_MAX);
        }

        // 3. Track nearest hovered clickable discovery beacon across all 48 real human discoveries
        let mut best_hover: Option<(u32, f32, f32)> = None;
        if inside_mon && over_desktop && !self.cosmos_scrubbing && raw_u < 0.92 {
            let a = aspect.max(1.0);
            let mut best_d = 0.068f32;
            for i in 0..COSMOS_DISCOVERIES_48.len() {
                if let Some((du, dv, _vis)) =
                    cosmos_discovery_screen_uv(i, self.cosmos_zoom, elapsed_sec, aspect, cursor)
                {
                    let d = (((raw_u - du) * a).powi(2) + (raw_v - dv).powi(2)).sqrt();
                    if d < best_d {
                        best_d = d;
                        best_hover = Some((i as u32, du, dv));
                    }
                }
            }
        }
        if let Some((hid, hu, hv)) = best_hover {
            if self.cosmos_hover_id != Some(hid) {
                self.cosmos_hud_dirty = true;
            }
            self.cosmos_hover_id = Some(hid);
            self.cosmos_hover_uv = (hu, hv);
        } else {
            if self.cosmos_hover_id.is_some() {
                self.cosmos_hud_dirty = true;
            }
            self.cosmos_hover_id = None;
        }
    }

    /// Packs interactive parameters into `ShaderUniforms::interact` (`float4 uInteract`).
    pub fn pack_uniform(&self, theme: LiveWallpaperTheme) -> [f32; 4] {
        match theme {
            LiveWallpaperTheme::InteractivePeriodicTable => {
                let z_val = if let Some(z) = self.selected_id {
                    z as f32
                } else if let Some(cat) = self.category_filter {
                    -(cat as f32 + 1.0)
                } else {
                    0.0
                };
                [self.focus_uv.0, self.focus_uv.1, z_val, self.focus_mix]
            }
            LiveWallpaperTheme::IsometricCozyDesk => {
                let flags = (if self.desk_lamp_day { 1.0 } else { 0.0 })
                    + (if self.desk_vinyl_on { 2.0 } else { 0.0 });
                [self.focus_uv.0, self.focus_uv.1, flags, 0.0]
            }
            LiveWallpaperTheme::InteractiveSolarOrrery
            | LiveWallpaperTheme::ConstellationStarAtlas
            | LiveWallpaperTheme::LiveNightEarthGlobe
            | LiveWallpaperTheme::MarsExplorer3D => {
                let id_f = self.selected_id.map(|v| (v + 1) as f32).unwrap_or(0.0);
                [self.focus_uv.0, self.focus_uv.1, id_f, self.focus_mix]
            }
            LiveWallpaperTheme::ObservableUniverse3D => {
                let id_f = if let Some(v) = self.selected_id {
                    (v + 1) as f32
                } else if self.cosmos_hud_ready && self.focus_mix <= 0.004 {
                    -1.0
                } else {
                    0.0
                };
                [self.focus_uv.0, self.focus_uv.1, id_f, self.focus_mix]
            }
            _ => [0.5, 0.5, 0.0, 0.0],
        }
    }

    /// Returns exact `(K/L/M/N, O/P/Q/shell_count)` electron shell occupancy for Periodic Table,
    /// or `(cosmos_zoom/tour/scrub/vel, hover_u/hover_v/hover_on/0)` for `ObservableUniverse3D`.
    pub fn pack_periodic_shells(&self, theme: LiveWallpaperTheme) -> ([f32; 4], [f32; 4]) {
        if theme == LiveWallpaperTheme::ObservableUniverse3D {
            return (
                [
                    self.cosmos_zoom,
                    if self.cosmos_tour { 1.0 } else { 0.0 },
                    if self.cosmos_scrubbing { 1.0 } else { 0.0 },
                    self.cosmos_zoom_vel,
                ],
                [
                    self.cosmos_hover_uv.0,
                    self.cosmos_hover_uv.1,
                    if self.cosmos_hover_id.is_some() { 1.0 } else { 0.0 },
                    if self.cosmos_show_scale_ruler { 1.0 } else { 0.0 },
                ],
            );
        }
        if theme != LiveWallpaperTheme::InteractivePeriodicTable {
            return ([0.0; 4], [0.0; 4]);
        }
        let Some(z) = self.selected_id else {
            return ([0.0; 4], [0.0; 4]);
        };
        let Some(el) = ELEMENTS_118.iter().find(|e| e.z as u32 == z) else {
            return ([0.0; 4], [0.0; 4]);
        };
        let mut s7 = [0.0f32; 7];
        for (i, &cnt) in el.shells.iter().take(7).enumerate() {
            s7[i] = cnt as f32;
        }
        (
            [s7[0], s7[1], s7[2], s7[3]],
            [s7[4], s7[5], s7[6], el.shells.len() as f32],
        )
    }

    /// Handles a desktop left-click at normalized monitor UV `(u, v)`.
    /// `cursor` is `(cam_u, cam_v, mouse_active, orbit_pan_x)` so 3D camera hit-testing matches HLSL!
    pub fn handle_click(
        &mut self,
        theme: LiveWallpaperTheme,
        u: f32,
        v: f32,
        elapsed_sec: f32,
        aspect: f32,
        cursor: (f32, f32, f32, f32),
    ) -> bool {
        if !u.is_finite() || !v.is_finite() {
            return false;
        }
        let u = u.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);
        let elapsed_sec = if elapsed_sec.is_finite() { elapsed_sec } else { 0.0 };
        let aspect = if aspect.is_finite() { aspect.clamp(0.5, 6.0) } else { 16.0 / 9.0 };
        match theme {
            LiveWallpaperTheme::InteractivePeriodicTable => {
                // 1. Check top Quantum Bento category filter pills (`y ∈ 0.068..0.145, x ∈ 0.12..0.88`)
                if (0.068..=0.145).contains(&v) && (0.12..=0.88).contains(&u) {
                    let w_sum: f32 = PT_LEGEND_WEIGHTS.iter().sum();
                    let mut cur = 0.12f32;
                    let mut idx = 9u8;
                    for (ci, &wt) in PT_LEGEND_WEIGHTS.iter().enumerate() {
                        let sw = 0.76 * (wt / w_sum);
                        if u <= cur + sw {
                            idx = ci as u8;
                            break;
                        }
                        cur += sw;
                    }
                    if self.category_filter == Some(idx) {
                        self.category_filter = None;
                    } else {
                        self.category_filter = Some(idx);
                        self.selected_id = None;
                    }
                    return true;
                }
                // 2. Check all 118 elements
                for el in &ELEMENTS_118 {
                    let (x0, y0, x1, y1) = pt_cell_rect_uv(el.col, el.row);
                    if u >= x0 && u <= x1 && v >= y0 && v <= y1 {
                        let z = el.z as u32;
                        if self.selected_id == Some(z) {
                            self.selected_id = None;
                        } else {
                            self.selected_id = Some(z);
                            self.category_filter = None;
                            self.focus_uv = (
                                ((x0 + x1) * 0.5).clamp(0.30, 0.70),
                                ((y0 + y1) * 0.5).clamp(0.28, 0.70),
                            );
                            self.overlay_dirty = true;
                        }
                        return true;
                    }
                }
                if self.selected_id.is_some() || self.category_filter.is_some() {
                    self.selected_id = None;
                    self.category_filter = None;
                    return true;
                }
                false
            }
            LiveWallpaperTheme::InteractiveSolarOrrery => {
                let mut hit: Option<(usize, f32, f32)> = None;
                let mut best_d = 0.065f32;
                let a = aspect.max(1.0);
                for i in 0..PLANETS_8.len() {
                    let (pu, pv, _vz) = solar_planet_screen_uv(i, elapsed_sec, aspect, cursor);
                    let d = (((u - pu) * a).powi(2) + (v - pv).powi(2)).sqrt();
                    if d < best_d {
                        best_d = d;
                        hit = Some((i, pu, pv));
                    }
                }
                if let Some((idx, pu, pv)) = hit {
                    if self.selected_id == Some(idx as u32) {
                        self.selected_id = None;
                    } else {
                        self.selected_id = Some(idx as u32);
                        self.focus_uv = (pu.clamp(0.30, 0.70), pv.clamp(0.28, 0.70));
                        self.overlay_dirty = true;
                    }
                    return true;
                }
                if self.selected_id.is_some() {
                    self.selected_id = None;
                    return true;
                }
                false
            }
            LiveWallpaperTheme::ConstellationStarAtlas => {
                use crate::live_wallpaper_stellarium::{stellarium_constellation_screen_uv, STELLARIUM_24};
                let mut hit: Option<(usize, f32, f32)> = None;
                let mut best_d = 0.125f32;
                let a = aspect.max(1.0);
                for i in 0..STELLARIUM_24.len() {
                    if let Some((cu, cv, _dz)) =
                        stellarium_constellation_screen_uv(i, elapsed_sec, aspect, cursor)
                    {
                        let d = (((u - cu) * a).powi(2) + (v - cv).powi(2)).sqrt();
                        if d < best_d {
                            best_d = d;
                            hit = Some((i, cu, cv));
                        }
                    }
                }
                if let Some((idx, cu, cv)) = hit {
                    if self.selected_id == Some(idx as u32) {
                        self.selected_id = None;
                    } else {
                        self.selected_id = Some(idx as u32);
                        self.focus_uv = (cu.clamp(0.30, 0.70), cv.clamp(0.28, 0.70));
                        self.overlay_dirty = true;
                    }
                    return true;
                }
                if self.selected_id.is_some() {
                    self.selected_id = None;
                    return true;
                }
                false
            }
            LiveWallpaperTheme::LiveNightEarthGlobe => {
                use crate::live_wallpaper_geo_earth::{geo_earth_city_screen_uv, GEO_CITIES_24};
                let a = aspect.max(1.0);
                let mut hit: Option<(usize, f32, f32)> = None;
                let mut best_d = 0.068f32;
                for i in 0..GEO_CITIES_24.len() {
                    if let Some((cu, cv, _z)) =
                        geo_earth_city_screen_uv(i, elapsed_sec, aspect, cursor)
                    {
                        let d = (((u - cu) * a).powi(2) + (v - cv).powi(2)).sqrt();
                        if d < best_d {
                            best_d = d;
                            hit = Some((i, cu, cv));
                        }
                    }
                }
                if let Some((idx, cu, cv)) = hit {
                    if self.selected_id == Some(idx as u32) {
                        self.selected_id = None;
                    } else {
                        self.selected_id = Some(idx as u32);
                        self.focus_uv = (cu.clamp(0.30, 0.70), cv.clamp(0.28, 0.70));
                        self.overlay_dirty = true;
                    }
                    return true;
                }
                if self.selected_id.is_some() {
                    self.selected_id = None;
                    return true;
                }
                false
            }
            #[cfg(feature = "store-plus")]
            LiveWallpaperTheme::MarsExplorer3D => {
                use crate::live_wallpaper_plus::{mars_landmark_screen_uv, MARS_LANDMARKS_16};
                let a = aspect.max(1.0);
                let mut hit: Option<(usize, f32, f32)> = None;
                let mut best_d = 0.072f32;
                for i in 0..MARS_LANDMARKS_16.len() {
                    if let Some((lu, lv, _z)) =
                        mars_landmark_screen_uv(i, elapsed_sec, aspect, cursor)
                    {
                        let d = (((u - lu) * a).powi(2) + (v - lv).powi(2)).sqrt();
                        if d < best_d {
                            best_d = d;
                            hit = Some((i, lu, lv));
                        }
                    }
                }
                if let Some((idx, lu, lv)) = hit {
                    if self.selected_id == Some(idx as u32) {
                        self.selected_id = None;
                    } else {
                        self.selected_id = Some(idx as u32);
                        self.focus_uv = (lu.clamp(0.30, 0.70), lv.clamp(0.28, 0.70));
                        self.overlay_dirty = true;
                    }
                    return true;
                }
                if self.selected_id.is_some() {
                    self.selected_id = None;
                    return true;
                }
                false
            }
            LiveWallpaperTheme::ObservableUniverse3D => {
                use crate::live_wallpaper_cosmos::{
                    cosmos_discovery_screen_uv, cosmos_ruler_v_to_z, COSMOS_DISCOVERIES_48,
                    COSMOS_EPOCH_STOPS, COSMOS_Z_MAX,
                };
                // 1. If a Discovery Dossier modal is open, clicking anywhere closes it cleanly
                if self.selected_id.is_some() {
                    self.selected_id = None;
                    return true;
                }
                // 2. Right-edge Glass Logarithmic Scale Ruler click / epoch snap (`u >= 0.928, v ∈ 0.12..0.78`, only when enabled!)
                if self.cosmos_show_scale_ruler && u >= 0.928 && (0.12..=0.78).contains(&v) {
                    let mut target_z = cosmos_ruler_v_to_z(v);
                    for &(ez, _, _) in &COSMOS_EPOCH_STOPS {
                        let ev = 0.14 + (0.76 - 0.14) * (ez / COSMOS_Z_MAX);
                        if (v - ev).abs() < 0.017 {
                            target_z = ez;
                            break;
                        }
                    }
                    self.cosmos_tour = false;
                    self.cosmos_scrubbing = true;
                    self.cosmos_zoom_target = target_z.clamp(0.0, COSMOS_Z_MAX);
                    self.cosmos_hud_dirty = true;
                    return true;
                }
                // 3. Right-edge `[+]` / `[−]` / `[▶/⏸]` Glass HUD Controls (only when scale ruler is enabled!)
                if self.cosmos_show_scale_ruler && u >= 0.928 && (0.78..=0.90).contains(&v) {
                    let a = aspect.max(1.0);
                    let btns = [0.800f32, 0.836, 0.872];
                    let mut hit_btn = None;
                    for (bi, &by) in btns.iter().enumerate() {
                        let d = (((u - 0.966) * a).powi(2) + (v - by).powi(2)).sqrt();
                        if d < 0.032 {
                            hit_btn = Some(bi);
                            break;
                        }
                    }
                    if let Some(bi) = hit_btn {
                        match bi {
                            0 => {
                                // `[+]` Zoom In toward Earth
                                self.cosmos_tour = false;
                                self.cosmos_zoom_target =
                                    (self.cosmos_zoom_target - 1.55).clamp(0.0, COSMOS_Z_MAX);
                            }
                            1 => {
                                // `[−]` Zoom Out toward 93B ly CMB
                                self.cosmos_tour = false;
                                self.cosmos_zoom_target =
                                    (self.cosmos_zoom_target + 1.55).clamp(0.0, COSMOS_Z_MAX);
                            }
                            _ => {
                                // `[▶/⏸]` Toggle Auto-Odyssey Cosmic Tour
                                self.cosmos_tour = !self.cosmos_tour;
                                self.cosmos_tour_pause = 0.0;
                            }
                        }
                        self.cosmos_hud_dirty = true;
                        return true;
                    }
                }
                // 4. Click any of the 48 real human space discoveries to open its 4K NASA/JWST Dossier!
                let a = aspect.max(1.0);
                const BASE_HIT_R: f32 = 0.088;
                let mut hit: Option<(usize, f32, f32)> = None;
                let mut best_d = f32::MAX;
                for i in 0..COSMOS_DISCOVERIES_48.len() {
                    if let Some((du, dv, _vis)) =
                        cosmos_discovery_screen_uv(i, self.cosmos_zoom, elapsed_sec, aspect, cursor)
                    {
                        let d = (((u - du) * a).powi(2) + (v - dv).powi(2)).sqrt();
                        let max_r = if i == 0 && self.cosmos_zoom < 0.65 {
                            0.36
                        } else if i + 1 == COSMOS_DISCOVERIES_48.len() && self.cosmos_zoom > 19.1 {
                            0.24
                        } else {
                            BASE_HIT_R
                        };
                        if d < max_r && d < best_d {
                            best_d = d;
                            hit = Some((i, du, dv));
                        }
                    }
                }
                if let Some((idx, du, dv)) = hit {
                    self.selected_id = Some(idx as u32);
                    self.focus_uv = (du.clamp(0.32, 0.65), dv.clamp(0.30, 0.68));
                    self.cosmos_hud_ready = false;
                    self.overlay_dirty = true;
                    return true;
                }
                false
            }
            LiveWallpaperTheme::IsometricCozyDesk => {
                if (0.28..=0.50).contains(&u) && (0.30..=0.62).contains(&v) {
                    self.desk_lamp_day = !self.desk_lamp_day;
                    self.focus_uv = (u, v);
                    return true;
                }
                if (0.52..=0.76).contains(&u) && (0.38..=0.72).contains(&v) {
                    self.desk_vinyl_on = !self.desk_vinyl_on;
                    self.focus_uv = (u, v);
                    return true;
                }
                if (0.22..=0.78).contains(&u) && (0.16..=0.84).contains(&v) {
                    self.desk_lamp_day = !self.desk_lamp_day;
                    self.focus_uv = (u, v);
                    return true;
                }
                false
            }
            _ => false,
        }
    }
}

// ============================================================================
// 4. Direct2D Software Render Helper (Renders Straight to RGBA8 Byte Vector)
// ============================================================================

#[inline]
fn rgb_f(hex: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a,
    }
}

unsafe fn make_tf(
    dw: &IDWriteFactory,
    fam: PCWSTR,
    sz: f32,
    weight: DWRITE_FONT_WEIGHT,
    align: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT,
) -> Option<IDWriteTextFormat> {
    let tf = dw
        .CreateTextFormat(
            fam,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            sz,
            w!("en-US"),
        )
        .ok()?;
    let _ = tf.SetTextAlignment(align);
    let _ = tf.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
    let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
    Some(tf)
}

unsafe fn draw_txt(
    rt: &ID2D1RenderTarget,
    text: &str,
    tf: &IDWriteTextFormat,
    rc: D2D_RECT_F,
    color: D2D1_COLOR_F,
) {
    if let Ok(br) = rt.CreateSolidColorBrush(&color, None) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        rt.DrawText(
            &wide,
            tf,
            &rc,
            &br,
            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE,
            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

unsafe fn fill_linear_rounded(
    rt: &ID2D1RenderTarget,
    rr: &D2D1_ROUNDED_RECT,
    p0: (f32, f32),
    p1: (f32, f32),
    stops: &[D2D1_GRADIENT_STOP],
) {
    if let Ok(coll) = rt.CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: Vector2 { X: p0.0, Y: p0.1 },
            endPoint: Vector2 { X: p1.0, Y: p1.1 },
        };
        if let Ok(br) = rt.CreateLinearGradientBrush(&props, None, &coll) {
            rt.FillRoundedRectangle(rr, &br);
        }
    }
}

unsafe fn fill_radial_ellipse(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    stops: &[D2D1_GRADIENT_STOP],
) {
    if let Ok(coll) = rt.CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
        let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
            center: Vector2 { X: cx, Y: cy },
            gradientOriginOffset: Vector2 { X: 0.0, Y: 0.0 },
            radiusX: rx.max(1.0),
            radiusY: ry.max(1.0),
        };
        if let Ok(br) = rt.CreateRadialGradientBrush(&props, None, &coll) {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: rx,
                    radiusY: ry,
                },
                &br,
            );
        }
    }
}

/// Renders using Direct2D + DirectWrite into a fresh RGBA8 pixel buffer (converting BGRA -> RGBA).
/// Uses an RAII GDI guard so `HDC` and `HBITMAP` are ALWAYS released cleanly even on error paths.
fn render_d2d_to_rgba<F>(w: u32, h: u32, draw: F) -> Result<Vec<u8>, String>
where
    F: FnOnce(&ID2D1Factory, &ID2D1RenderTarget, &IDWriteFactory, f32, f32),
{
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return Err(format!("Invalid D2D offscreen size: {}x{}", w, h));
    }
    struct GdiGuard {
        hdc: windows::Win32::Graphics::Gdi::HDC,
        hbmp: windows::Win32::Graphics::Gdi::HBITMAP,
        old: windows::Win32::Graphics::Gdi::HGDIOBJ,
    }
    impl Drop for GdiGuard {
        fn drop(&mut self) {
            unsafe {
                if !self.hdc.0.is_null() {
                    if !self.old.0.is_null() {
                        SelectObject(self.hdc, self.old);
                    }
                    if !self.hbmp.0.is_null() {
                        let _ = DeleteObject(self.hbmp.into());
                    }
                    let _ = DeleteDC(self.hdc);
                } else if !self.hbmp.0.is_null() {
                    let _ = DeleteObject(self.hbmp.into());
                }
            }
        }
    }
    unsafe {
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
            .map_err(|e| format!("D2D factory: {}", e))?;
        let dw: IDWriteFactory = DWriteCreateFactory(
            windows::Win32::Graphics::DirectWrite::DWRITE_FACTORY_TYPE_SHARED,
        )
        .map_err(|e| format!("DW factory: {}", e))?;
        let hdc = CreateCompatibleDC(None);
        if hdc.0.is_null() {
            return Err("CreateCompatibleDC returned null".to_string());
        }
        let mut gdi = GdiGuard {
            hdc,
            hbmp: windows::Win32::Graphics::Gdi::HBITMAP::default(),
            old: windows::Win32::Graphics::Gdi::HGDIOBJ::default(),
        };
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
            .map_err(|e| format!("CreateDIBSection: {}", e))?;
        gdi.hbmp = hbmp;
        if bits.is_null() {
            return Err("CreateDIBSection returned null pixel buffer".to_string());
        }
        gdi.old = SelectObject(hdc, hbmp.into());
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
            .map_err(|e| format!("CreateDCRenderTarget: {}", e))?;
        let rc = RECT {
            left: 0,
            top: 0,
            right: w as i32,
            bottom: h as i32,
        };
        dc_rt
            .BindDC(hdc, &rc)
            .map_err(|e| format!("BindDC: {}", e))?;
        let rt: ID2D1RenderTarget = dc_rt.cast().map_err(|e| format!("cast rt: {}", e))?;
        rt.BeginDraw();
        rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        draw(&d2d, &rt, &dw, w as f32, h as f32);
        let _ = rt.EndDraw(None, None);
        // Drop D2D render targets explicitly before GdiGuard releases the bound HDC/DIBSection
        drop(rt);
        drop(dc_rt);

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
        drop(gdi);
        Ok(rgba)
    }
}

// ============================================================================
// 5. 4K Widescreen Split Bento Glass Inspector Modals (`1320x800` `overlay_srv`!)
// ============================================================================

pub fn bake_interactive_overlay_rgba(
    theme: LiveWallpaperTheme,
    selected_id: u32,
    variant: u8,
    high_res: bool,
) -> Result<(Vec<u8>, u32, u32), String> {
    let (ow, oh) = if high_res { (1320u32, 800u32) } else { (660u32, 400u32) };
    let mut rgba = render_d2d_to_rgba(ow, oh, |_d2d, rt, dw, w, h| unsafe {
        let s = h / 800.0;
        let draw_bento_frame = |accent: u32, bg_top: u32, bg_bot: u32| {
            let pad = 20.0 * s;
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: pad, top: pad, right: w - pad, bottom: h - pad },
                radiusX: 36.0 * s,
                radiusY: 36.0 * s,
            };
            fill_linear_rounded(
                rt,
                &rr,
                (0.0, pad),
                (0.0, h - pad),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(bg_top, 0.96) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(bg_bot, 0.98) },
                ],
            );
            // Subtle top-left frosted specular sheen + crisp dual glass bezel
            if let Ok(in_br) = rt.CreateSolidColorBrush(&rgb_f(0xFFFFFF, 0.08), None) {
                let in_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: pad + 3.0 * s, top: pad + 3.0 * s, right: w - pad - 3.0 * s, bottom: h - pad - 3.0 * s },
                    radiusX: 33.0 * s,
                    radiusY: 33.0 * s,
                };
                rt.DrawRoundedRectangle(&in_rr, &in_br, 1.5 * s, None);
            }
            if let Ok(bd_br) = rt.CreateSolidColorBrush(&rgb_f(accent, 0.88), None) {
                rt.DrawRoundedRectangle(&rr, &bd_br, 3.2 * s, None);
            }
            // Top glowing accent pill bar centered along modal header
            let top_pill = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: w * 0.36, top: pad - 1.5 * s, right: w * 0.64, bottom: pad + 4.5 * s },
                radiusX: 3.0 * s,
                radiusY: 3.0 * s,
            };
            if let Ok(pb) = rt.CreateSolidColorBrush(&rgb_f(accent, 1.0), None) {
                rt.FillRoundedRectangle(&top_pill, &pb);
            }
        };

        let draw_metric_row = |y_top: f32, label: &str, value: &str, accent: u32| {
            let r_row = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: w * 0.48, top: y_top, right: w - 58.0 * s, bottom: y_top + 74.0 * s },
                radiusX: 16.0 * s,
                radiusY: 16.0 * s,
            };
            if let Ok(rbg) = rt.CreateSolidColorBrush(&rgb_f(0x162034, 0.72), None) {
                rt.FillRoundedRectangle(&r_row, &rbg);
            }
            if let Ok(rbd) = rt.CreateSolidColorBrush(&rgb_f(accent, 0.24), None) {
                rt.DrawRoundedRectangle(&r_row, &rbd, 1.4 * s, None);
            }
            if let Some(tf_k) = make_tf(dw, w!("Cascadia Mono"), 18.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                draw_txt(rt, label, &tf_k, D2D_RECT_F { left: w * 0.50, top: y_top + 8.0 * s, right: w * 0.74, bottom: y_top + 34.0 * s }, rgb_f(0x8FA4C4, 0.92));
            }
            if let Some(tf_v) = make_tf(dw, w!("Segoe UI Variable Display"), 27.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                draw_txt(rt, value, &tf_v, D2D_RECT_F { left: w * 0.50, top: y_top + 32.0 * s, right: w - 68.0 * s, bottom: y_top + 70.0 * s }, rgb_f(0xF6FAFF, 0.98));
            }
        };

        match theme {
            LiveWallpaperTheme::InteractivePeriodicTable => {
                let Some(el) = ELEMENTS_118.iter().find(|e| e.z as u32 == selected_id) else {
                    return;
                };
                let (cat_name, base_hex) = PERIODIC_CATEGORIES[el.cat as usize];
                let accent = if (variant & 1) == 1 { 0x5CE1FF } else { base_hex };
                draw_bento_frame(accent, 0x0E1626, 0x080D18);

                // Left Dedicated Quantum Orbital Chamber (`center = (0.245 * w, 0.52 * h)` — ZERO text collision!)
                let cx = w * 0.245;
                let cy = h * 0.52;
                let ch_r = h * 0.36;
                fill_radial_ellipse(
                    rt,
                    cx,
                    cy,
                    ch_r * 1.05,
                    ch_r * 1.05,
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(accent, 0.16) },
                        D2D1_GRADIENT_STOP { position: 0.72, color: rgb_f(0x050912, 0.92) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x080E1C, 0.95) },
                    ],
                );
                if let Ok(ring_b) = rt.CreateSolidColorBrush(&rgb_f(accent, 0.34), None) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: ch_r, radiusY: ch_r }, &ring_b, 2.0 * s, None);
                }
                if let Some(tf_ch) = make_tf(dw, w!("Cascadia Mono"), 16.5 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER) {
                    draw_txt(rt, "QUANTUM ORBITAL CHAMBER", &tf_ch, D2D_RECT_F { left: cx - ch_r, top: 56.0 * s, right: cx + ch_r, bottom: 92.0 * s }, rgb_f(0x90A8C8, 0.85));
                }
                // Glowing central atomic nucleus core (live electrons orbit smoothly around this in HLSL!)
                fill_radial_ellipse(
                    rt,
                    cx,
                    cy,
                    30.0 * s,
                    30.0 * s,
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0xFFFFFF, 1.0) },
                        D2D1_GRADIENT_STOP { position: 0.45, color: rgb_f(accent, 0.95) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(accent, 0.0) },
                    ],
                );

                // Right Telemetry Column (`x ∈ 0.48 .. 0.95`): Category Pill + Z + Giant Symbol + Name + Mass + Shell Chips!
                let cat_pill = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: w * 0.48, top: 68.0 * s, right: w * 0.79, bottom: 112.0 * s },
                    radiusX: 22.0 * s,
                    radiusY: 22.0 * s,
                };
                if let Ok(cpb) = rt.CreateSolidColorBrush(&rgb_f(accent, 0.18), None) {
                    rt.FillRoundedRectangle(&cat_pill, &cpb);
                }
                if let Ok(cpd) = rt.CreateSolidColorBrush(&rgb_f(accent, 0.65), None) {
                    rt.DrawRoundedRectangle(&cat_pill, &cpd, 1.6 * s, None);
                }
                if let Some(tf_cat) = make_tf(dw, w!("Cascadia Mono"), 18.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER) {
                    draw_txt(rt, &cat_name.to_uppercase(), &tf_cat, cat_pill.rect, rgb_f(accent, 0.98));
                }
                if let Some(tf_z) = make_tf(dw, w!("Segoe UI Variable Display"), 46.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(rt, &format!("#{}", el.z), &tf_z, D2D_RECT_F { left: w * 0.81, top: 60.0 * s, right: w - 48.0 * s, bottom: 118.0 * s }, rgb_f(accent, 0.98));
                }

                // Giant Symbol + Full Element Name + Atomic Mass (100% isolated from Bohr chamber!)
                if let Some(tf_sym) = make_tf(dw, w!("Segoe UI Variable Display"), 154.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(rt, el.sym, &tf_sym, D2D_RECT_F { left: w * 0.48, top: 132.0 * s, right: w * 0.72, bottom: 326.0 * s }, rgb_f(0xFFFFFF, 1.0));
                }
                if let Some(tf_nm) = make_tf(dw, w!("Segoe UI Variable Display"), 54.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(rt, el.name, &tf_nm, D2D_RECT_F { left: w * 0.48, top: 328.0 * s, right: w - 48.0 * s, bottom: 400.0 * s }, rgb_f(accent, 0.98));
                }
                draw_metric_row(422.0 * s, "STANDARD ATOMIC WEIGHT", &format!("{} u", el.mass), accent);
                draw_metric_row(512.0 * s, "GRID POSITION", &format!("Group {}  •  Period {}", el.col + 1, (el.row + 1).min(7)), accent);

                // Structured Electron Shell Energy Pills (`K:2  L:8  M:18 ...`)
                if let Some(tf_sl) = make_tf(dw, w!("Cascadia Mono"), 17.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(rt, "ELECTRON SHELL OCCUPANCY", &tf_sl, D2D_RECT_F { left: w * 0.48, top: 606.0 * s, right: w - 58.0 * s, bottom: 636.0 * s }, rgb_f(0x8FA4C4, 0.92));
                }
                let shell_names = ["K", "L", "M", "N", "O", "P", "Q"];
                let n_sh = el.shells.len().max(1);
                let avail_w = (w - 58.0 * s) - w * 0.48;
                let gap = 10.0 * s;
                let chip_w = ((avail_w - gap * (n_sh.saturating_sub(1) as f32)) / (n_sh as f32)).min(108.0 * s);
                if let Some(tf_sc) = make_tf(dw, w!("Cascadia Mono"), 21.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER) {
                    for (si, &cnt) in el.shells.iter().enumerate() {
                        let x0 = w * 0.48 + (si as f32) * (chip_w + gap);
                        let chip = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: x0, top: 644.0 * s, right: x0 + chip_w, bottom: 702.0 * s },
                            radiusX: 14.0 * s,
                            radiusY: 14.0 * s,
                        };
                        if let Ok(cbg) = rt.CreateSolidColorBrush(&rgb_f(accent, 0.16), None) {
                            rt.FillRoundedRectangle(&chip, &cbg);
                        }
                        if let Ok(cbd) = rt.CreateSolidColorBrush(&rgb_f(accent, 0.58), None) {
                            rt.DrawRoundedRectangle(&chip, &cbd, 1.5 * s, None);
                        }
                        let lbl = format!("{}:{}", shell_names.get(si).copied().unwrap_or("S"), cnt);
                        draw_txt(rt, &lbl, &tf_sc, chip.rect, rgb_f(0xFFFFFF, 0.98));
                    }
                }
            }
            LiveWallpaperTheme::InteractiveSolarOrrery => {
                let idx = (selected_id as usize).min(PLANETS_8.len() - 1);
                let pl = &PLANETS_8[idx];
                let accent = if (variant & 1) == 1 { 0xFFD06B } else { 0x6CD4FF };
                draw_bento_frame(accent, 0x0B1324, 0x060A15);

                // Left 3D Planet Showcase Chamber (3D raytraced sphere + tilted Z-sorted rings composited cleanly after D2D pass!)
                let px = w * 0.245;
                let py = h * 0.50;
                let pr = 128.0 * s;
                fill_radial_ellipse(
                    rt,
                    px,
                    py,
                    pr * 1.90,
                    pr * 1.90,
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(pl.color, 0.26) },
                        D2D1_GRADIENT_STOP { position: 0.65, color: rgb_f(pl.color, 0.06) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(pl.color, 0.0) },
                    ],
                );

                // Right Unclipped NASA Planetary Telemetry
                if let Some(tf_sub) = make_tf(dw, w!("Cascadia Mono"), 20.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(rt, &format!("SOLAR SYSTEM  •  PLANET 0{}", idx + 1), &tf_sub, D2D_RECT_F { left: w * 0.48, top: 82.0 * s, right: w - 58.0 * s, bottom: 118.0 * s }, rgb_f(accent, 0.92));
                }
                if let Some(tf_t) = make_tf(dw, w!("Segoe UI Variable Display"), 84.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(rt, &pl.name.to_uppercase(), &tf_t, D2D_RECT_F { left: w * 0.48, top: 120.0 * s, right: w - 58.0 * s, bottom: 222.0 * s }, rgb_f(0xFFFFFF, 1.0));
                }
                if let Some(tf_k) = make_tf(dw, w!("Segoe UI Variable Text"), 30.0 * s, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(rt, pl.kind, &tf_k, D2D_RECT_F { left: w * 0.48, top: 224.0 * s, right: w - 58.0 * s, bottom: 272.0 * s }, rgb_f(accent, 0.95));
                }
                draw_metric_row(310.0 * s, "EQUATORIAL DIAMETER", pl.diam, accent);
                draw_metric_row(404.0 * s, "NATURAL SATELLITES", pl.moons, accent);
                draw_metric_row(498.0 * s, "SIDEREAL ORBITAL PERIOD", pl.period, accent);
                draw_metric_row(592.0 * s, "MEAN HELIOCENTRIC TRACK", &format!("{:.2} AU Scaled 3D Ecliptic", SOLAR_3D_ORBIT_R[idx] * 3.8), accent);
            }
            LiveWallpaperTheme::ConstellationStarAtlas => {
                use crate::live_wallpaper_stellarium::STELLARIUM_24;
                let idx = (selected_id as usize).min(STELLARIUM_24.len() - 1);
                let c = &STELLARIUM_24[idx];
                let accent = if (variant & 1) == 1 { 0xF2CA7A } else { 0x7ED0FF };
                draw_bento_frame(accent, 0x0A1326, 0x050A16);

                // Left J2000 Star Chart Viewport (tangent-plane projection around constellation center!)
                let cx = w * 0.245;
                let cy = h * 0.50;
                let vp_r = h * 0.37;
                fill_radial_ellipse(
                    rt,
                    cx,
                    cy,
                    vp_r,
                    vp_r,
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0x102242, 0.92) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x050B18, 0.96) },
                    ],
                );
                if let Ok(vbd) = rt.CreateSolidColorBrush(&rgb_f(accent, 0.36), None) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: vp_r, radiusY: vp_r }, &vbd, 2.0 * s, None);
                }

                // Project stars locally relative to `(c.center_ra_h, c.center_dec_deg)`
                let cos_d0 = c.center_dec_deg.to_radians().cos().max(0.22);
                let mut local_pts: Vec<(f32, f32, f32, u32)> = Vec::with_capacity(c.stars.len());
                let mut max_span = 4.0f32;
                for &(ra_h, dec_d, sz_m, hex) in c.stars {
                    let mut dra = (ra_h - c.center_ra_h) * 15.0;
                    if dra > 180.0 { dra -= 360.0; }
                    if dra < -180.0 { dra += 360.0; }
                    let dx = -dra * cos_d0; // East-left sky chart convention
                    let dy = -(dec_d - c.center_dec_deg);
                    max_span = max_span.max(dx.abs()).max(dy.abs());
                    local_pts.push((dx, dy, sz_m, hex));
                }
                let scale_deg = (vp_r * 0.76) / max_span.max(3.5);
                if let Ok(lbr) = rt.CreateSolidColorBrush(&rgb_f(accent, 0.72), None) {
                    for &(a, b) in c.edges {
                        let pa = local_pts[a];
                        let pb = local_pts[b];
                        rt.DrawLine(
                            Vector2 { X: cx + pa.0 * scale_deg, Y: cy + pa.1 * scale_deg },
                            Vector2 { X: cx + pb.0 * scale_deg, Y: cy + pb.1 * scale_deg },
                            &lbr,
                            3.0 * s,
                            None,
                        );
                    }
                }
                for &(dx, dy, sz_m, hex) in &local_pts {
                    let sx = cx + dx * scale_deg;
                    let sy = cy + dy * scale_deg;
                    let r = 6.2 * sz_m * s;
                    fill_radial_ellipse(rt, sx, sy, r * 3.0, r * 3.0, &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(hex, 0.70) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(hex, 0.0) },
                    ]);
                    if let Ok(sbr) = rt.CreateSolidColorBrush(&rgb_f(0xFFFFFF, 1.0), None) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sx, Y: sy }, radiusX: r, radiusY: r }, &sbr);
                    }
                }

                // Right Stellarium J2000 Telemetry
                if let Some(tf_iau) = make_tf(dw, w!("Cascadia Mono"), 20.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(rt, &format!("IAU DESIGNATION  •  {}", c.iau), &tf_iau, D2D_RECT_F { left: w * 0.48, top: 82.0 * s, right: w - 58.0 * s, bottom: 118.0 * s }, rgb_f(accent, 0.95));
                }
                if let Some(tf_t) = make_tf(dw, w!("Segoe UI Variable Display"), 76.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(rt, &c.name.to_uppercase(), &tf_t, D2D_RECT_F { left: w * 0.48, top: 120.0 * s, right: w - 58.0 * s, bottom: 216.0 * s }, rgb_f(0xFFFFFF, 1.0));
                }
                if let Some(tf_s) = make_tf(dw, w!("Segoe UI Variable Text"), 30.0 * s, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(rt, c.subtitle, &tf_s, D2D_RECT_F { left: w * 0.48, top: 218.0 * s, right: w - 58.0 * s, bottom: 268.0 * s }, rgb_f(accent, 0.94));
                }
                draw_metric_row(308.0 * s, "PRIMARY LUCIDA STAR", c.alpha_star, accent);
                let ra_h_int = c.center_ra_h.floor() as i32;
                let ra_m_int = ((c.center_ra_h - ra_h_int as f32) * 60.0).round() as i32;
                draw_metric_row(402.0 * s, "J2000 CELESTIAL COORDINATES", &format!("RA {:02}h {:02}m  •  Dec {:+.1}°", ra_h_int, ra_m_int, c.center_dec_deg), accent);
                draw_metric_row(496.0 * s, "STELLAR DISTANCE RANGE", c.dist, accent);
                draw_metric_row(590.0 * s, "CATALOGED ASTERISM", &format!("{} Primary Stars  •  {} Segments", c.stars.len(), c.edges.len()), accent);
            }
            LiveWallpaperTheme::LiveNightEarthGlobe => {
                use crate::live_wallpaper_geo_earth::GEO_CITIES_24;
                let idx = (selected_id as usize).min(GEO_CITIES_24.len() - 1);
                let city = &GEO_CITIES_24[idx];
                let accent = if (variant & 1) == 1 { 0x5CE8D4 } else { 0xFFC25C };
                draw_bento_frame(accent, 0x091324, 0x050A14);

                let st = GetSystemTime();
                let utc_mins = (st.wHour as i32) * 60 + (st.wMinute as i32);
                let local_mins = (utc_mins + city.tz_mins).rem_euclid(1440);
                let hh = local_mins / 60;
                let mm = local_mins % 60;
                let is_daytime = (6..18).contains(&hh);
                let tz_h = city.tz_mins / 60;
                let tz_m = city.tz_mins.abs() % 60;
                let tz_str = if tz_m == 0 {
                    format!("UTC{:+}", tz_h)
                } else {
                    format!("UTC{:+}:{:02}", tz_h, tz_m)
                };
                let time_str = format!("{:02}:{:02}", hh, mm);

                // Left Live Orbital World Clock Dial
                let cx = w * 0.245;
                let cy = h * 0.50;
                let dial_r = h * 0.35;
                fill_radial_ellipse(rt, cx, cy, dial_r, dial_r, &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(accent, 0.16) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x050B16, 0.95) },
                ]);
                if let Ok(dbd) = rt.CreateSolidColorBrush(&rgb_f(accent, 0.45), None) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: dial_r, radiusY: dial_r }, &dbd, 2.5 * s, None);
                }
                if let Some(tf_tm) = make_tf(dw, w!("Segoe UI Variable Display"), 118.0 * s, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_TEXT_ALIGNMENT_CENTER) {
                    draw_txt(rt, &time_str, &tf_tm, D2D_RECT_F { left: cx - dial_r, top: cy - 76.0 * s, right: cx + dial_r, bottom: cy + 56.0 * s }, rgb_f(0xFFFFFF, 1.0));
                }
                if let Some(tf_tz) = make_tf(dw, w!("Cascadia Mono"), 24.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER) {
                    draw_txt(rt, &tz_str, &tf_tz, D2D_RECT_F { left: cx - dial_r, top: cy + 62.0 * s, right: cx + dial_r, bottom: cy + 106.0 * s }, rgb_f(accent, 0.96));
                }

                // Right WGS84 Geodetic Telemetry
                if let Some(tf_tag) = make_tf(dw, w!("Cascadia Mono"), 20.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(rt, "WGS84 GEODETIC STATION", &tf_tag, D2D_RECT_F { left: w * 0.48, top: 82.0 * s, right: w - 58.0 * s, bottom: 118.0 * s }, rgb_f(accent, 0.94));
                }
                if let Some(tf_c) = make_tf(dw, w!("Segoe UI Variable Display"), 76.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(rt, &city.name.to_uppercase(), &tf_c, D2D_RECT_F { left: w * 0.48, top: 120.0 * s, right: w - 58.0 * s, bottom: 216.0 * s }, rgb_f(0xFFFFFF, 1.0));
                }
                if let Some(tf_r) = make_tf(dw, w!("Segoe UI Variable Text"), 30.0 * s, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(rt, city.region, &tf_r, D2D_RECT_F { left: w * 0.48, top: 218.0 * s, right: w - 58.0 * s, bottom: 268.0 * s }, rgb_f(0xB8CCE8, 0.94));
                }
                let coord_str = format!(
                    "{:.2}° {}  •  {:.2}° {}",
                    city.lat.abs(),
                    if city.lat >= 0.0 { "N" } else { "S" },
                    city.lon.abs(),
                    if city.lon >= 0.0 { "E" } else { "W" },
                );
                draw_metric_row(314.0 * s, "WGS84 COORDINATES", &coord_str, accent);
                draw_metric_row(410.0 * s, "STANDARD TIME ZONE", &format!("{} (Live Sync)", tz_str), accent);
                draw_metric_row(506.0 * s, "LOCAL SOLAR ILLUMINATION", if is_daytime { "Daylit Hemisphere" } else { "Night-Side City Lights" }, accent);
            }
            #[cfg(feature = "store-plus")]
            LiveWallpaperTheme::MarsExplorer3D => {
                use crate::live_wallpaper_plus::MARS_LANDMARKS_16;
                let idx = (selected_id as usize).min(MARS_LANDMARKS_16.len() - 1);
                let lm = &MARS_LANDMARKS_16[idx];
                let dust_storm = (variant & 1) == 1;
                let accent = if dust_storm { 0xFFB85C } else { lm.accent_hex };
                draw_bento_frame(accent, 0x1A0C08, 0x0A0504);

                // Left 3D Raytraced MOLA Orbital Closeup Chamber (composited in 2x2 SSAA after D2D pass!)
                let cx = w * 0.245;
                let cy = h * 0.495;
                let pr = 148.0 * s;
                fill_radial_ellipse(
                    rt,
                    cx,
                    cy,
                    pr * 1.55,
                    pr * 1.55,
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(accent, 0.22) },
                        D2D1_GRADIENT_STOP { position: 0.65, color: rgb_f(0xD85C2A, 0.08) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x0A0504, 0.0) },
                    ],
                );
                if let Ok(ring_b) = rt.CreateSolidColorBrush(&rgb_f(accent, 0.34), None) {
                    rt.DrawEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: pr * 1.15, radiusY: pr * 1.15 },
                        &ring_b,
                        1.5 * s,
                        None,
                    );
                }
                let lat_str = format!("{:.2}° {}", lm.lat.abs(), if lm.lat >= 0.0 { "N" } else { "S" });
                let lon_str = format!("{:.2}° {}", lm.lon.abs(), if lm.lon >= 0.0 { "E" } else { "W" });
                let lon_e360 = lm.lon.rem_euclid(360.0);
                if let Some(tf_cap) = make_tf(dw, w!("Cascadia Mono"), 19.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER) {
                    draw_txt(
                        rt,
                        &format!("MOLA TARGET LOCK  •  {} / {}", lat_str, lon_str),
                        &tf_cap,
                        D2D_RECT_F { left: 42.0 * s, top: cy + pr * 1.24, right: w * 0.45, bottom: cy + pr * 1.24 + 34.0 * s },
                        rgb_f(accent, 0.92),
                    );
                }

                // Right NASA MOLA Planetary Telemetry
                if let Some(tf_tag) = make_tf(dw, w!("Cascadia Mono"), 20.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    let mode_tag = if dust_storm { "DUST STORM TELEMETRY" } else { "NASA MOLA ORBITAL SCAN" };
                    draw_txt(
                        rt,
                        &format!("{}  •  SITE {:02}", mode_tag, idx + 1),
                        &tf_tag,
                        D2D_RECT_F { left: w * 0.48, top: 80.0 * s, right: w - 58.0 * s, bottom: 116.0 * s },
                        rgb_f(accent, 0.94),
                    );
                }
                let title_sz = if lm.name.len() > 15 { 60.0 * s } else { 70.0 * s };
                if let Some(tf_t) = make_tf(dw, w!("Segoe UI Variable Display"), title_sz, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(
                        rt,
                        &lm.name.to_uppercase(),
                        &tf_t,
                        D2D_RECT_F { left: w * 0.48, top: 118.0 * s, right: w - 58.0 * s, bottom: 208.0 * s },
                        rgb_f(0xFFFFFF, 1.0),
                    );
                }
                if let Some(tf_s) = make_tf(dw, w!("Segoe UI Variable Text"), 28.0 * s, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(
                        rt,
                        lm.category,
                        &tf_s,
                        D2D_RECT_F { left: w * 0.48, top: 212.0 * s, right: w - 58.0 * s, bottom: 258.0 * s },
                        rgb_f(0xF0C8AE, 0.94),
                    );
                }
                draw_metric_row(296.0 * s, "AREOCENTRIC COORDINATES", &format!("{}  •  {} ({:.1}° E)", lat_str, lon_str, lon_e360), accent);
                draw_metric_row(390.0 * s, "MOLA ELEVATION & SCALE", lm.elevation, accent);
                draw_metric_row(484.0 * s, "EXPLORATION & MISSIONS", lm.mission, accent);
                draw_metric_row(578.0 * s, "GEOLOGICAL PROFILE", lm.geology, accent);
            }
            LiveWallpaperTheme::ObservableUniverse3D => {
                use crate::live_wallpaper_cosmos::COSMOS_DISCOVERIES_48;
                let idx = (selected_id as usize).min(COSMOS_DISCOVERIES_48.len() - 1);
                let d = &COSMOS_DISCOVERIES_48[idx];
                let accent = d.accent_hex;
                draw_bento_frame(accent, 0x0A1224, 0x040812);

                // Left Circular NASA / JWST / Hubble / EHT / WMAP Plate Chamber
                // (actual photograph or 3D procedural sphere composited after D2D pass!)
                let cx = w * 0.245;
                let cy = h * 0.485;
                let pr = 166.0 * s;
                fill_radial_ellipse(
                    rt,
                    cx,
                    cy,
                    pr * 1.48,
                    pr * 1.48,
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(accent, 0.22) },
                        D2D1_GRADIENT_STOP { position: 0.68, color: rgb_f(0x162C52, 0.08) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x040812, 0.0) },
                    ],
                );
                if let Ok(ring_b) = rt.CreateSolidColorBrush(&rgb_f(accent, 0.36), None) {
                    rt.DrawEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: pr * 1.10, radiusY: pr * 1.10 },
                        &ring_b,
                        1.6 * s,
                        None,
                    );
                }
                let plate_caption = if d.photo_file.is_empty() {
                    "3D LOGARITHMIC SCALE TELEMETRY"
                } else {
                    "NASA / ESA ARCHIVE PHOTO"
                };
                if let Some(tf_cap) = make_tf(dw, w!("Cascadia Mono"), 17.5 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER) {
                    draw_txt(
                        rt,
                        plate_caption,
                        &tf_cap,
                        D2D_RECT_F { left: 34.0 * s, top: cy + pr * 1.16, right: w * 0.455, bottom: cy + pr * 1.16 + 32.0 * s },
                        rgb_f(accent, 0.90),
                    );
                }

                // Right Column: Scientific Discovery Dossier (`x = w * 0.465 .. w - 52 * s`)
                let rx0 = w * 0.465;
                let rx1 = w - 52.0 * s;
                let scale_exp = if d.log10_dist_m < 0.0 {
                    if idx == 0 { 6.8 } else if d.frame == 1 { 8.8 } else { 20.4 }
                } else {
                    d.log10_dist_m
                };
                if let Some(tf_tag) = make_tf(dw, w!("Cascadia Mono"), 19.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(
                        rt,
                        &format!("DISCOVERY {:02}/{}  •  SCALE 10^{:.1} m", idx + 1, COSMOS_DISCOVERIES_48.len(), scale_exp),
                        &tf_tag,
                        D2D_RECT_F { left: rx0, top: 68.0 * s, right: rx1, bottom: 102.0 * s },
                        rgb_f(accent, 0.95),
                    );
                }
                let title_sz = if d.name.len() > 24 {
                    44.0 * s
                } else if d.name.len() > 18 {
                    52.0 * s
                } else {
                    62.0 * s
                };
                if let Some(tf_t) = make_tf(dw, w!("Segoe UI Variable Display"), title_sz, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(
                        rt,
                        &d.name.to_uppercase(),
                        &tf_t,
                        D2D_RECT_F { left: rx0, top: 102.0 * s, right: rx1, bottom: 184.0 * s },
                        rgb_f(0xFFFFFF, 1.0),
                    );
                }
                if let Some(tf_sub) = make_tf(dw, w!("Segoe UI Variable Text"), 25.0 * s, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(
                        rt,
                        d.category,
                        &tf_sub,
                        D2D_RECT_F { left: rx0, top: 184.0 * s, right: rx1, bottom: 228.0 * s },
                        rgb_f(0xB8D2F0, 0.94),
                    );
                }

                let draw_cosmos_row = |y_top: f32, label: &str, value: &str| {
                    let r_row = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: rx0, top: y_top, right: rx1, bottom: y_top + 76.0 * s },
                        radiusX: 15.0 * s,
                        radiusY: 15.0 * s,
                    };
                    if let Ok(rbg) = rt.CreateSolidColorBrush(&rgb_f(0x131F36, 0.78), None) {
                        rt.FillRoundedRectangle(&r_row, &rbg);
                    }
                    if let Ok(rbd) = rt.CreateSolidColorBrush(&rgb_f(accent, 0.25), None) {
                        rt.DrawRoundedRectangle(&r_row, &rbd, 1.3 * s, None);
                    }
                    if let Some(tf_k) = make_tf(dw, w!("Cascadia Mono"), 16.5 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                        draw_txt(rt, label, &tf_k, D2D_RECT_F { left: rx0 + 20.0 * s, top: y_top + 8.0 * s, right: rx1 - 16.0 * s, bottom: y_top + 32.0 * s }, rgb_f(0x88A8CE, 0.92));
                    }
                    let val_sz = if value.len() > 54 {
                        18.5 * s
                    } else if value.len() > 42 {
                        21.0 * s
                    } else if value.len() > 32 {
                        23.5 * s
                    } else {
                        26.0 * s
                    };
                    if let Some(tf_v) = make_tf(dw, w!("Segoe UI Variable Display"), val_sz, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                        draw_txt(rt, value, &tf_v, D2D_RECT_F { left: rx0 + 20.0 * s, top: y_top + 32.0 * s, right: rx1 - 16.0 * s, bottom: y_top + 70.0 * s }, rgb_f(0xF6FAFF, 0.99));
                    }
                };

                draw_cosmos_row(250.0 * s, "DISCOVERY & MISSION", d.discoverer);
                draw_cosmos_row(340.0 * s, "TRUE DISTANCE & SCALE", d.distance_str);
                draw_cosmos_row(430.0 * s, "LIGHT-TRAVEL TIME", d.light_time);
                draw_cosmos_row(520.0 * s, "SCIENTIFIC SIGNIFICANCE", d.scale_fact);

                // Clean visible copyright-compliant agency attribution bar (no logos, no endorsement!)
                if let Some(tf_cr) = make_tf(dw, w!("Cascadia Mono"), 16.5 * s, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING) {
                    draw_txt(
                        rt,
                        &format!("CREDIT: {}", d.credit),
                        &tf_cr,
                        D2D_RECT_F { left: rx0 + 4.0 * s, top: 618.0 * s, right: rx1, bottom: 652.0 * s },
                        rgb_f(0x8EA8C8, 0.88),
                    );
                }
                if let Some(tf_hint) = make_tf(dw, w!("Cascadia Mono"), 15.5 * s, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER) {
                    draw_txt(
                        rt,
                        "CLICK ANYWHERE ON DESKTOP TO CLOSE DOSSIER  •  DRAG RIGHT SCALE RULER TO EXPLORE 20 ORDERS OF MAGNITUDE",
                        &tf_hint,
                        D2D_RECT_F { left: 48.0 * s, top: 722.0 * s, right: w - 48.0 * s, bottom: 758.0 * s },
                        rgb_f(0x708CAE, 0.78),
                    );
                }
            }
            _ => {}
        }
    })?;
    if matches!(theme, LiveWallpaperTheme::InteractiveSolarOrrery) {
        composite_solar_planet_preview(&mut rgba, ow, oh, selected_id);
    } else if matches!(theme, LiveWallpaperTheme::ObservableUniverse3D) {
        crate::live_wallpaper_cosmos::composite_cosmos_discovery_preview(&mut rgba, ow, oh, selected_id);
    } else {
        #[cfg(feature = "store-plus")]
        if matches!(theme, LiveWallpaperTheme::MarsExplorer3D) {
            crate::live_wallpaper_plus::composite_mars_landmark_preview(&mut rgba, ow, oh, selected_id, variant);
        }
    }
    Ok((rgba, ow, oh))
}

/// Bakes the ultra-minimalist Christopher Nolan / *Interstellar* IMAX 70mm film telemetry HUD
/// (`tOverlay` when no Discovery Dossier modal is open):
/// - Top-Left Borderless Cinema Title Block (champagne-gold hairline + tracked uppercase epoch & scale)
/// - Far-Right Whisper-Subtle Scale Ruler Milestone Labels (no boxes, warm gold active marker)
/// - Hover-Only Target-Lock Callout (zero cluttered boxes obstructing the universe!)
#[allow(clippy::too_many_arguments)]
pub fn bake_cosmos_hud_rgba(
    zoom_z: f32,
    tour_active: bool,
    show_info_hud: bool,
    show_scale_ruler: bool,
    hover_id: Option<u32>,
    elapsed_sec: f32,
    aspect: f32,
    cursor: (f32, f32, f32, f32),
    high_res: bool,
) -> Result<(Vec<u8>, u32, u32), String> {
    use crate::live_wallpaper_cosmos::{
        cosmos_discovery_screen_uv, cosmos_scale_readout, COSMOS_DISCOVERIES_48,
        COSMOS_EPOCH_STOPS, COSMOS_Z_MAX,
    };
    let (hw, hh) = if high_res { (1600u32, 900u32) } else { (1280u32, 720u32) };
    let (epoch_title, rad_str, lt_str) = cosmos_scale_readout(zoom_z);
    let log_m = 7.20 + zoom_z;

    let rgba = render_d2d_to_rgba(hw, hh, |_d2d, rt, dw, w, h| unsafe {
        let s = h / 900.0;
        let draw_film_txt = |txt: &str, tf: &IDWriteTextFormat, rc: D2D_RECT_F, col: D2D1_COLOR_F| {
            // Subtle 2-pass film drop shadow for 100% legibility over bright stars without any UI box!
            let sh = D2D_RECT_F {
                left: rc.left + 1.4 * s,
                top: rc.top + 1.4 * s,
                right: rc.right + 1.4 * s,
                bottom: rc.bottom + 1.4 * s,
            };
            draw_txt(rt, txt, tf, sh, rgb_f(0x010205, 0.88));
            draw_txt(rt, txt, tf, rc, col);
        };

        // 1. TOP-LEFT BORDERLESS IMAX FILM TELEMETRY (Optional via user setting `cosmos_show_info_hud` — Image 2!)
        if show_info_hud {
            let x_bar = w * 0.026;
            let y_top = h * 0.036;
            let accent_hex = if tour_active { 0xF5C97B } else { 0xDFC492 };
            if let Ok(ab) = rt.CreateSolidColorBrush(&rgb_f(accent_hex, 0.82), None) {
                rt.DrawLine(
                    Vector2 { X: x_bar, Y: y_top + 4.0 * s },
                    Vector2 { X: x_bar, Y: y_top + 74.0 * s },
                    &ab,
                    1.8 * s,
                    None,
                );
            }

            let tx0 = x_bar + 16.0 * s;
            let tx1 = w * 0.44;
            if let Some(tf_ey) = make_tf(dw, w!("Cascadia Mono"), 12.2 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                draw_film_txt(
                    &format!("SCALE 10^{:.1} m   ·   RADIUS {}   ·   {}", log_m, rad_str.to_uppercase(), lt_str.to_uppercase()),
                    &tf_ey,
                    D2D_RECT_F { left: tx0, top: y_top, right: tx1, bottom: y_top + 22.0 * s },
                    rgb_f(accent_hex, 0.86),
                );
            }
            if let Some(tf_ep) = make_tf(dw, w!("Segoe UI Variable Display"), 28.0 * s, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_TEXT_ALIGNMENT_LEADING) {
                draw_film_txt(
                    epoch_title,
                    &tf_ep,
                    D2D_RECT_F { left: tx0 - 1.0 * s, top: y_top + 20.0 * s, right: tx1, bottom: y_top + 56.0 * s },
                    rgb_f(0xF8F5EE, 0.96),
                );
            }
            if let Some(tf_rd) = make_tf(dw, w!("Cascadia Mono"), 11.0 * s, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING) {
                let sub_line = if tour_active {
                    "AUTO-ODYSSEY CINEMA TOUR  ·  CLICK ANY OBJECT TO INSPECT"
                } else if show_scale_ruler {
                    "DRAG RIGHT SCALE TO TRAVERSE 20 ORDERS OF MAGNITUDE  ·  CLICK ANY BODY"
                } else {
                    "USE AUTUMNDECK APP TO PLAY / JUMP SCALES  ·  CLICK ANY BODY"
                };
                draw_film_txt(
                    sub_line,
                    &tf_rd,
                    D2D_RECT_F { left: tx0, top: y_top + 56.0 * s, right: tx1 + 80.0 * s, bottom: y_top + 76.0 * s },
                    rgb_f(0x9AA9BE, 0.72),
                );
            }
        }

        // 2. FAR-RIGHT WHISPER-SUBTLE LOGARITHMIC SCALE MILESTONES (Optional via `cosmos_show_scale_ruler` — Image 3!)
        if show_scale_ruler {
            let ruler_short = [
                "EARTH",
                "MOON",
                "SOLAR SYSTEM",
                "VOYAGER",
                "NEBULAE",
                "MILKY WAY",
                "CMB · 93B LY",
            ];
            let mut nearest_ei = 0usize;
            let mut nearest_dz = 999.0f32;
            for (ei, &(ez, _, _)) in COSMOS_EPOCH_STOPS.iter().enumerate() {
                let dz = (zoom_z - ez).abs();
                if dz < nearest_dz {
                    nearest_dz = dz;
                    nearest_ei = ei;
                }
            }
            if let Some(tf_rl) = make_tf(dw, w!("Cascadia Mono"), 11.4 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING) {
                for (ei, &(ez, _, _)) in COSMOS_EPOCH_STOPS.iter().enumerate() {
                    let ev = 0.14 + (0.76 - 0.14) * (ez / COSMOS_Z_MAX);
                    let py = ev * h;
                    let active = ei == nearest_ei;
                    let right_x = w * 0.946;
                    let left_x = w * 0.830;
                    if active {
                        if let Ok(tbr) = rt.CreateSolidColorBrush(&rgb_f(0xF5D28B, 0.85), None) {
                            rt.DrawLine(
                                Vector2 { X: right_x + 2.0 * s, Y: py },
                                Vector2 { X: right_x + 11.0 * s, Y: py },
                                &tbr,
                                1.2 * s,
                                None,
                            );
                        }
                    }
                    let rc = D2D_RECT_F { left: left_x, top: py - 11.0 * s, right: right_x - 2.0 * s, bottom: py + 11.0 * s };
                    draw_film_txt(
                        ruler_short[ei],
                        &tf_rl,
                        rc,
                        if active { rgb_f(0xF7DFAC, 0.96) } else { rgb_f(0x9BAAC0, 0.50) },
                    );
                }
            }
        }

        // 3. POETIC UNDERSTATED "EARTH" ORIGIN WHISPER (Only when zoomed out to cosmic distances >= 15.2)
        if zoom_z >= 15.2 {
            let hx = w * 0.50;
            let hy = h * 0.485;
            if let Some(tf_h) = make_tf(dw, w!("Cascadia Mono"), 10.6 * s, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER) {
                draw_film_txt(
                    "EARTH",
                    &tf_h,
                    D2D_RECT_F { left: hx - 64.0 * s, top: hy + 16.0 * s, right: hx + 64.0 * s, bottom: hy + 34.0 * s },
                    rgb_f(0x8FE6FF, 0.72),
                );
            }
        }

        // 4. HOVER-ONLY CINEMA TARGET LOCK (Clean unobstructed IMAX frame until cursor inspects a discovery!)
        if let Some(hid) = hover_id {
            let idx = (hid as usize).min(COSMOS_DISCOVERIES_48.len() - 1);
            if let Some((du, dv, _vis)) = cosmos_discovery_screen_uv(idx, zoom_z, elapsed_sec, aspect, cursor) {
                let d = &COSMOS_DISCOVERIES_48[idx];
                let px = du * w;
                let py = dv * h;
                let title_up = d.name.to_uppercase();
                let short_dist = d.distance_str.split("  •  ").next().unwrap_or(d.distance_str);
                let sub_txt = format!("{}   ·   CLICK TO INSPECT", short_dist.to_uppercase());
                let box_w = ((title_up.len().max(sub_txt.len()) as f32) * 8.0 * s + 24.0 * s).clamp(180.0 * s, 360.0 * s);
                let go_left = du > 0.62;
                let lx0 = if go_left { (px - 34.0 * s - box_w).max(20.0 * s) } else { (px + 34.0 * s).min(w * 0.84 - box_w) };
                let ly0 = (py - 24.0 * s).clamp(h * 0.14, h * 0.78);

                if let Ok(lbr) = rt.CreateSolidColorBrush(&rgb_f(0xF5D28B, 0.78), None) {
                    let ax = if go_left { lx0 + box_w } else { lx0 };
                    rt.DrawLine(Vector2 { X: px, Y: py }, Vector2 { X: ax, Y: ly0 + 18.0 * s }, &lbr, 1.15 * s, None);
                    rt.DrawEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: 9.0 * s, radiusY: 9.0 * s },
                        &lbr,
                        1.15 * s,
                        None,
                    );
                }
                let align = if go_left { DWRITE_TEXT_ALIGNMENT_TRAILING } else { DWRITE_TEXT_ALIGNMENT_LEADING };
                if let Some(tf_n) = make_tf(dw, w!("Segoe UI Variable Display"), 18.5 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, align) {
                    draw_film_txt(
                        &title_up,
                        &tf_n,
                        D2D_RECT_F { left: lx0, top: ly0, right: lx0 + box_w, bottom: ly0 + 24.0 * s },
                        rgb_f(0xFBF9F4, 0.98),
                    );
                }
                if let Some(tf_s) = make_tf(dw, w!("Cascadia Mono"), 11.2 * s, DWRITE_FONT_WEIGHT_NORMAL, align) {
                    draw_film_txt(
                        &sub_txt,
                        &tf_s,
                        D2D_RECT_F { left: lx0, top: ly0 + 24.0 * s, right: lx0 + box_w, bottom: ly0 + 42.0 * s },
                        rgb_f(0xF5D28B, 0.90),
                    );
                }
            }
        }
    })?;
    Ok((rgba, hw, hh))
}

/// Composites a photographic 2x2 supersampled raytraced 3D planet + Z-sorted tilted ring system
/// into the left showcase slot of the `InteractiveSolarOrrery` inspection card.
fn composite_solar_planet_preview(rgba: &mut [u8], ow: u32, oh: u32, selected_id: u32) {
    let idx = (selected_id as usize).min(PLANETS_8.len() - 1);
    let pl = &PLANETS_8[idx];
    let s = (oh as f32) / 800.0;
    let cx = (ow as f32) * 0.245;
    let cy = (oh as f32) * 0.50;
    let pr = 128.0 * s;

    // Tilt ring plane: pitch forward 23 deg around X, roll -14 deg around Z
    let (sp, cp) = (0.3907f32, 0.9205f32);
    let (sr, cr) = (-0.2419f32, 0.9703f32);
    // Light direction (from upper-left front in camera space, y points down)
    let l_len = (0.58f32 * 0.58 + 0.44 * 0.44 + 0.685 * 0.685).sqrt();
    let lx = -0.58 / l_len;
    let ly = -0.44 / l_len;
    let lz = 0.685 / l_len;

    let min_x = ((cx - pr * 2.35).floor().max(0.0) as u32).min(ow.saturating_sub(1));
    let max_x = ((cx + pr * 2.35).ceil().min((ow - 1) as f32) as u32).min(ow.saturating_sub(1));
    let min_y = ((cy - pr * 1.45).floor().max(0.0) as u32).min(oh.saturating_sub(1));
    let max_y = ((cy + pr * 1.45).ceil().min((oh - 1) as f32) as u32).min(oh.saturating_sub(1));

    let hash2 = |x: f32, y: f32| -> f32 {
        let v = (x * 127.1 + y * 311.7).sin() * 43758.5453;
        v - v.floor()
    };
    let smooth_noise = |x: f32, y: f32| -> f32 {
        let ix = x.floor();
        let iy = y.floor();
        let fx = x - ix;
        let fy = y - iy;
        let ux = fx * fx * (3.0 - 2.0 * fx);
        let uy = fy * fy * (3.0 - 2.0 * fy);
        let a = hash2(ix, iy);
        let b = hash2(ix + 1.0, iy);
        let c = hash2(ix, iy + 1.0);
        let d = hash2(ix + 1.0, iy + 1.0);
        (a + (b - a) * ux) + ((c - a) + (a - b - c + d) * ux) * uy
    };
    let fbm = |x: f32, y: f32| -> f32 {
        smooth_noise(x, y) * 0.55
            + smooth_noise(x * 2.03 + 4.1, y * 2.03 - 1.7) * 0.30
            + smooth_noise(x * 4.17 - 2.3, y * 4.17 + 5.3) * 0.15
    };
    let mix3 = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] {
        let k = t.clamp(0.0, 1.0);
        [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k]
    };

    for py in min_y..=max_y {
        for px_i in min_x..=max_x {
            let mut acc = [0.0f32; 4];
            for sy in 0..2 {
                for sx in 0..2 {
                    let fx = (px_i as f32 + 0.25 + 0.5 * (sx as f32) - cx) / pr;
                    let fy = (py as f32 + 0.25 + 0.5 * (sy as f32) - cy) / pr;

                    // 1. Evaluate 3D Sphere Intersection (oblate for Saturn/Jupiter!)
                    let oblate = if idx == 5 { 1.09 } else if idx == 4 { 1.05 } else { 1.0 };
                    let fy_sph = fy * oblate;
                    let r2 = fx * fx + fy_sph * fy_sph;
                    let has_sph = r2 <= 1.0;
                    let (sph_z, mut sph_col, mut sph_a) = if has_sph {
                        let nz = (1.0 - r2).max(0.0).sqrt();
                        let nx = fx;
                        let ny = fy_sph;
                        // Tilted latitude/longitude for textures
                        let lon = nx.atan2(nz);
                        let lat = (ny * cr - nz * sr * 0.2).clamp(-1.0, 1.0);
                        let lat_n = lat * 0.5 + 0.5;
                        let n1 = fbm(lon * 3.4 + 2.1, lat * 6.5 + 1.3);
                        let n2 = fbm(lon * 7.2 - 3.7, lat * 12.0 + 4.9);

                        let base: [f32; 3] = match idx {
                            0 => {
                                // Mercury craters
                                let crat = (fbm(lon * 8.0, lat * 8.0) - 0.5).abs() * 2.0;
                                mix3([0.52, 0.49, 0.45], [0.80, 0.76, 0.70], (n1 * 0.65 + crat * 0.35).clamp(0.0, 1.0))
                            }
                            1 => {
                                // Venus golden cloud chevrons
                                let sw = (lat * 10.0 + n1 * 2.5).sin() * 0.5 + 0.5;
                                mix3([0.78, 0.58, 0.32], [0.98, 0.88, 0.66], sw)
                            }
                            2 => {
                                // Earth oceans + emerald/ochre land + white clouds
                                let land_m = fbm(lon * 2.6 + 1.4, lat * 3.0 - 0.8);
                                let ocean = mix3([0.04, 0.18, 0.48], [0.10, 0.44, 0.76], n2);
                                let land = mix3([0.14, 0.44, 0.22], [0.64, 0.55, 0.34], n2);
                                let mut surf = if land_m > 0.52 { land } else { ocean };
                                if lat.abs() > 0.78 + n1 * 0.08 {
                                    surf = [0.92, 0.96, 1.0];
                                }
                                let cld = ((n2 - 0.48) * 3.2).clamp(0.0, 0.85);
                                mix3(surf, [0.96, 0.98, 1.0], cld)
                            }
                            3 => {
                                // Mars iron rust + basalt maria + polar ice cap
                                let rust = mix3([0.48, 0.19, 0.11], [0.88, 0.44, 0.25], n1);
                                if lat.abs() > 0.84 {
                                    mix3(rust, [0.95, 0.96, 0.98], 0.85)
                                } else {
                                    rust
                                }
                            }
                            4 => {
                                // Jupiter banded belts + Great Red Spot
                                let b = (lat * 18.0 + n1 * 1.9).sin() * 0.5 + 0.5;
                                let mut jup = mix3([0.56, 0.36, 0.24], [0.94, 0.86, 0.74], b);
                                let d_spot = ((lon - 0.28).powi(2) * 5.0 + (lat - 0.30).powi(2) * 18.0).sqrt();
                                if d_spot < 0.42 {
                                    jup = mix3(jup, [0.85, 0.28, 0.18], 1.0 - d_spot / 0.42);
                                }
                                jup
                            }
                            5 => {
                                // Saturn silky pale-gold, buttercream, and dusty ochre atmospheric zones
                                let zone = ((lat_n * 19.0 + n1 * 0.55).sin() * 0.5 + 0.5) * 0.72 + n2 * 0.28;
                                let pole = if lat.abs() > 0.78 { 0.45 } else { 0.0 };
                                let mut sat = mix3([0.66, 0.53, 0.34], [0.98, 0.90, 0.72], zone);
                                sat = mix3(sat, [0.76, 0.72, 0.58], pole);
                                sat
                            }
                            6 => {
                                // Uranus icy cyan-aqua
                                let band = (lat * 9.0 + n1 * 0.6).cos() * 0.5 + 0.5;
                                mix3([0.40, 0.82, 0.88], [0.76, 0.96, 0.98], band)
                            }
                            _ => {
                                // Neptune cobalt azure + bright methane streaks
                                let band = (lat * 12.0 + n2 * 1.4).sin() * 0.5 + 0.5;
                                mix3([0.10, 0.25, 0.72], [0.36, 0.62, 0.98], band)
                            }
                        };

                        let ndotl = (nx * lx + ny * ly + nz * lz).max(0.0);
                        let limb = nz.powf(0.32);
                        // Ring shadow cast onto Saturn's lower limb
                        let mut ring_shadow = 1.0f32;
                        if pl.has_rings && idx == 5 && lat > 0.04 && lat < 0.34 {
                            ring_shadow = 0.62 + 0.38 * ((lat - 0.19).abs() / 0.15).clamp(0.0, 1.0);
                        }
                        let shade = (0.10 + 0.98 * ndotl.powf(0.85) * ring_shadow) * limb;
                        let rim = (1.0 - nz).powi(3) * ndotl.sqrt() * 0.42;
                        let rim_col = if idx == 2 {
                            [0.35, 0.75, 1.0]
                        } else if idx == 5 {
                            [0.98, 0.88, 0.68]
                        } else {
                            [0.90, 0.94, 1.0]
                        };
                        let col = [
                            (base[0] * shade + rim_col[0] * rim).clamp(0.0, 1.0),
                            (base[1] * shade + rim_col[1] * rim).clamp(0.0, 1.0),
                            (base[2] * shade + rim_col[2] * rim).clamp(0.0, 1.0),
                        ];
                        // Anti-aliased edge
                        let edge = ((1.0 - r2.sqrt()) * pr * 0.9).clamp(0.0, 1.0);
                        (nz, col, edge)
                    } else {
                        (-99.0f32, [0.0; 3], 0.0f32)
                    };

                    // 2. Evaluate 3D Tilted Ring Plane Intersection (Saturn & Uranus)
                    if pl.has_rings {
                        // Roll point into unrolled frame
                        let ux = fx * cr + fy * sr;
                        let uy = -fx * sr + fy * cr;
                        // Plane equation in rolled frame: y * cp + z * sp = 0 => z_ring = -uy * cp / sp
                        let z_ring = -uy * cp / sp;
                        let y_ring = -uy / sp;
                        let rr = (ux * ux + y_ring * y_ring).sqrt();
                        let (r_in, r_out) = if idx == 5 { (1.24f32, 2.24f32) } else { (1.35f32, 1.72f32) };

                        if rr >= r_in && rr <= r_out {
                            // Front vs behind planet depth check
                            let ring_in_front = z_ring > sph_z;
                            if !has_sph || ring_in_front || sph_a < 1.0 {
                                let t_ring = (rr - r_in) / (r_out - r_in);
                                let fine = (t_ring * 42.0).sin() * 0.5 + 0.5;
                                let (rcol, mut r_alpha) = if idx == 5 {
                                    // Saturn C-ring, dense bright B-ring, dark Cassini Division (0.64..0.71), A-ring
                                    let cassini = if t_ring > 0.62 && t_ring < 0.70 { 0.10 } else { 1.0 };
                                    let c_dim = if t_ring < 0.22 { 0.38 } else if t_ring > 0.70 { 0.78 } else { 0.95 };
                                    let c_a = mix3([0.72, 0.62, 0.48], [0.98, 0.91, 0.76], fine * 0.6 + 0.4);
                                    (c_a, 0.88 * cassini * c_dim * (0.78 + 0.22 * fine))
                                } else {
                                    ([0.58, 0.88, 0.94], 0.34 * (0.6 + 0.4 * fine))
                                };
                                // Smooth inner & outer ring edge feather
                                let feather = ((t_ring * 14.0).min((1.0 - t_ring) * 14.0)).clamp(0.0, 1.0);
                                r_alpha *= feather;

                                // Planet shadow cast onto back-right ring
                                let mut r_shade = 1.0f32;
                                if !ring_in_front && ux > -0.15 && uy < 0.15 {
                                    let proj = ((ux - lx * z_ring).powi(2) + (uy - ly * z_ring).powi(2)).sqrt();
                                    if proj < 1.02 && ux > 0.05 {
                                        r_shade = 0.22 + 0.78 * ((proj - 0.85) / 0.17).clamp(0.0, 1.0);
                                    }
                                }
                                let lit_r = [rcol[0] * r_shade, rcol[1] * r_shade, rcol[2] * r_shade];

                                if !has_sph {
                                    sph_col = lit_r;
                                    sph_a = r_alpha;
                                } else if ring_in_front {
                                    // Composite translucent front ring OVER planet sphere
                                    sph_col = [
                                        sph_col[0] * (1.0 - r_alpha) + lit_r[0] * r_alpha,
                                        sph_col[1] * (1.0 - r_alpha) + lit_r[1] * r_alpha,
                                        sph_col[2] * (1.0 - r_alpha) + lit_r[2] * r_alpha,
                                    ];
                                } else {
                                    // Anti-aliased planet rim over back ring
                                    sph_col = [
                                        lit_r[0] * (1.0 - sph_a) + sph_col[0] * sph_a,
                                        lit_r[1] * (1.0 - sph_a) + sph_col[1] * sph_a,
                                        lit_r[2] * (1.0 - sph_a) + sph_col[2] * sph_a,
                                    ];
                                    sph_a = sph_a.max(r_alpha);
                                }
                            }
                        }
                    }

                    acc[0] += sph_col[0] * sph_a;
                    acc[1] += sph_col[1] * sph_a;
                    acc[2] += sph_col[2] * sph_a;
                    acc[3] += sph_a;
                }
            }
            let a = (acc[3] * 0.25).clamp(0.0, 1.0);
            if a > 0.002 {
                let di = ((py * ow + px_i) * 4) as usize;
                let sr = (acc[0] * 0.25) / a;
                let sg = (acc[1] * 0.25) / a;
                let sb = (acc[2] * 0.25) / a;
                let dr = (rgba[di] as f32) / 255.0;
                let dg = (rgba[di + 1] as f32) / 255.0;
                let db = (rgba[di + 2] as f32) / 255.0;
                rgba[di] = ((dr * (1.0 - a) + sr * a).clamp(0.0, 1.0) * 255.0) as u8;
                rgba[di + 1] = ((dg * (1.0 - a) + sg * a).clamp(0.0, 1.0) * 255.0) as u8;
                rgba[di + 2] = ((db * (1.0 - a) + sb * a).clamp(0.0, 1.0) * 255.0) as u8;
                rgba[di + 3] = rgba[di + 3].max((a * 255.0) as u8);
            }
        }
    }
}

// ============================================================================
// 6. 4K UHD Direct2D & Procedural Atlas / Scene Texture Bakers
// ============================================================================

pub fn bake_procedural_scene_pair(
    theme: LiveWallpaperTheme,
    high_res: bool,
) -> Result<Option<(Vec<u8>, u32, u32, Vec<u8>, u32, u32)>, String> {
    use crate::live_wallpaper_bakers_hd as hd;
    match theme {
        LiveWallpaperTheme::PaperTheaterLighthouse => {
            Ok(Some(hd::bake_aurora_cliffside_lighthouse_hd(high_res)?))
        }
        LiveWallpaperTheme::InteractivePeriodicTable => {
            Ok(Some(bake_periodic_table_atlas(high_res)?))
        }
        LiveWallpaperTheme::ConstellationStarAtlas => {
            Ok(Some(crate::live_wallpaper_stellarium::bake_stellarium_dome_4k(high_res)?))
        }
        LiveWallpaperTheme::InteractiveSolarOrrery => {
            Ok(Some(hd::bake_solar_orrery_atlas_hd(high_res)?))
        }
        LiveWallpaperTheme::LiveNightEarthGlobe => {
            Ok(Some(crate::live_wallpaper_geo_earth::bake_geo_earth_4k(high_res)?))
        }
        #[cfg(feature = "store-plus")]
        LiveWallpaperTheme::MarsExplorer3D => {
            Ok(Some(crate::live_wallpaper_plus::bake_mars_4k(high_res)?))
        }
        LiveWallpaperTheme::ObservableUniverse3D => {
            Ok(Some(crate::live_wallpaper_cosmos::bake_cosmos_4k(high_res)?))
        }
        LiveWallpaperTheme::SunsetSeaTrain => {
            Ok(Some(hd::bake_sunset_sea_train_hd(high_res)?))
        }
        LiveWallpaperTheme::IsometricCozyDesk => Ok(Some(hd::bake_isometric_cozy_desk_hd(high_res)?)),
        LiveWallpaperTheme::PixelNeonAlley => Ok(Some(hd::bake_pixel_neon_alley_hd())),
        LiveWallpaperTheme::StorybookTreehouse => Ok(Some(hd::bake_storybook_treehouse_hd(high_res)?)),
        LiveWallpaperTheme::NoirRooftopSearchlight => Ok(Some(hd::bake_noir_rooftop_hd(high_res)?)),
        LiveWallpaperTheme::KyotoLanternShadowbox => Ok(Some(hd::bake_kyoto_shadowbox_hd(high_res)?)),
        LiveWallpaperTheme::SkeletonHorologyCalibre => {
            Ok(Some(hd::bake_skeleton_horology_plate_hd(high_res)?))
        }
        _ => Ok(None),
    }
}

/// 100% Original 4K "Quantum Frosted-Glass Bento Lab" Periodic Table Atlas (`3840x2160` in `high_res`).
/// Rounded beveled frosted-obsidian element capsules with glowing top category bars, crisp white symbols,
/// and rounded frosted-glass top filter pills — zero copyright overlap with Lively Wallpaper!
fn bake_periodic_table_atlas(
    high_res: bool,
) -> Result<(Vec<u8>, u32, u32, Vec<u8>, u32, u32), String> {
    let (w, h) = if high_res { (3840u32, 2160u32) } else { (960u32, 540u32) };

    let art = render_d2d_to_rgba(w, h, |_d2d, rt, dw, wf, hf| unsafe {
        // 1. Deep Obsidian-Sapphire Quantum Laboratory Backdrop + Subtle Blueprint Micro-Grid
        let full_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: 0.0, top: 0.0, right: wf, bottom: hf },
            radiusX: 0.0,
            radiusY: 0.0,
        };
        fill_linear_rounded(
            rt,
            &full_rr,
            (0.0, 0.0),
            (0.0, hf),
            &[
                D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0x070B14, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.55, color: rgb_f(0x0B1220, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x060A12, 1.0) },
            ],
        );
        if let Ok(grid_b) = rt.CreateSolidColorBrush(&rgb_f(0x3A5888, 0.075), None) {
            let step = wf / 36.0;
            for gx in 1..36 {
                let x = gx as f32 * step;
                rt.DrawLine(Vector2 { X: x, Y: 0.0 }, Vector2 { X: x, Y: hf }, &grid_b, (hf * 0.0006).max(0.7), None);
            }
            let step_y = hf / 20.0;
            for gy in 1..20 {
                let y = gy as f32 * step_y;
                rt.DrawLine(Vector2 { X: 0.0, Y: y }, Vector2 { X: wf, Y: y }, &grid_b, (hf * 0.0006).max(0.7), None);
            }
        }

        // Subtle header title above filter pills
        if let Some(tf_hdr) = make_tf(dw, w!("Cascadia Mono"), hf * 0.0118, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER) {
            draw_txt(
                rt,
                "QUANTUM PERIODIC LABORATORY  •  SELECT CATEGORY OR ELEMENT TO INSPECT 3D SHELLS",
                &tf_hdr,
                D2D_RECT_F { left: wf * 0.14, top: hf * 0.032, right: wf * 0.86, bottom: hf * 0.064 },
                rgb_f(0x7E96BC, 0.78),
            );
        }

        // 2. Top 10 Frosted-Glass Category Filter Pill Chips (`x ∈ 0.12..0.88, y ∈ 0.078..0.128`)
        if let Some(tf_leg) = make_tf(dw, w!("Segoe UI Variable Text"), hf * 0.0112, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER) {
            let w_sum: f32 = PT_LEGEND_WEIGHTS.iter().sum();
            let total_w = wf * 0.76;
            let mut cur_x = wf * 0.12;
            let gap = wf * 0.0032;
            for (ci, &(label, col)) in PERIODIC_CATEGORIES.iter().enumerate() {
                let sw = total_w * (PT_LEGEND_WEIGHTS[ci] / w_sum);
                let pill = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cur_x + gap * 0.5,
                        top: hf * 0.082,
                        right: cur_x + sw - gap * 0.5,
                        bottom: hf * 0.126,
                    },
                    radiusX: hf * 0.020,
                    radiusY: hf * 0.020,
                };
                if let Ok(pbg) = rt.CreateSolidColorBrush(&rgb_f(0x131D30, 0.86), None) {
                    rt.FillRoundedRectangle(&pill, &pbg);
                }
                if let Ok(pbd) = rt.CreateSolidColorBrush(&rgb_f(col, 0.52), None) {
                    rt.DrawRoundedRectangle(&pill, &pbd, (hf * 0.0011).max(1.0), None);
                }
                // Glowing category LED dot inside left of pill
                if let Ok(dot_b) = rt.CreateSolidColorBrush(&rgb_f(col, 0.98), None) {
                    let dr = hf * 0.0046;
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: pill.rect.left + hf * 0.014, Y: (pill.rect.top + pill.rect.bottom) * 0.5 },
                            radiusX: dr,
                            radiusY: dr,
                        },
                        &dot_b,
                    );
                }
                draw_txt(
                    rt,
                    label,
                    &tf_leg,
                    D2D_RECT_F {
                        left: pill.rect.left + hf * 0.020,
                        top: pill.rect.top,
                        right: pill.rect.right - hf * 0.005,
                        bottom: pill.rect.bottom,
                    },
                    rgb_f(0xDCE8FA, 0.94),
                );
                cur_x += sw;
            }
        }

        // 3. Lanthanoid (57-71) & Actinoid (89-103) Frosted Bridge Capsules + Connector Guide
        let (p57_x0, p57_y0, p57_x1, p57_y1) = pt_cell_rect_uv(2, 5);
        let (p89_x0, p89_y0, p89_x1, p89_y1) = pt_cell_rect_uv(2, 6);
        let (la_x0, la_y0, _, la_y1) = pt_cell_rect_uv(3, 7);
        let (_, ac_y0, _, ac_y1) = pt_cell_rect_uv(3, 8);
        let pad = wf * 0.0026;
        let rad = wf * 0.0072;
        if let Ok(br_dim) = rt.CreateSolidColorBrush(&rgb_f(0x64789C, 0.42), None) {
            for &(x0, y0, x1, y1, txt, pcol) in &[
                (p57_x0, p57_y0, p57_x1, p57_y1, "57–71", 0xF078A8u32),
                (p89_x0, p89_y0, p89_x1, p89_y1, "89–103", 0xA86EE8u32),
            ] {
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x0 * wf + pad, top: y0 * hf + pad, right: x1 * wf - pad, bottom: y1 * hf - pad },
                    radiusX: rad,
                    radiusY: rad,
                };
                if let Ok(bg) = rt.CreateSolidColorBrush(&rgb_f(pcol, 0.10), None) {
                    rt.FillRoundedRectangle(&rr, &bg);
                }
                if let Ok(bd) = rt.CreateSolidColorBrush(&rgb_f(pcol, 0.48), None) {
                    rt.DrawRoundedRectangle(&rr, &bd, (hf * 0.0012).max(1.0), None);
                }
                if let Some(tf_p) = make_tf(dw, w!("Cascadia Mono"), hf * 0.0135, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER) {
                    draw_txt(rt, txt, &tf_p, rr.rect, rgb_f(pcol, 0.92));
                }
            }
            let bx = (p89_x0 + p89_x1) * 0.5 * wf;
            let by0 = p89_y1 * hf + hf * 0.003;
            let by1 = (ac_y0 + ac_y1) * 0.5 * hf;
            let lw_g = (hf * 0.0014).max(1.1);
            rt.DrawLine(Vector2 { X: bx, Y: by0 }, Vector2 { X: bx, Y: by1 }, &br_dim, lw_g, None);
            rt.DrawLine(Vector2 { X: bx, Y: (la_y0 + la_y1) * 0.5 * hf }, Vector2 { X: la_x0 * wf - wf * 0.003, Y: (la_y0 + la_y1) * 0.5 * hf }, &br_dim, lw_g, None);
            rt.DrawLine(Vector2 { X: bx, Y: by1 }, Vector2 { X: la_x0 * wf - wf * 0.003, Y: by1 }, &br_dim, lw_g, None);
        }

        // 4. All 118 Rounded Frosted-Glass Bento Element Capsules!
        let tf_z = make_tf(dw, w!("Cascadia Mono"), hf * 0.0108, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING);
        let tf_sym = make_tf(dw, w!("Segoe UI Variable Display"), hf * 0.0255, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER);
        let tf_name = make_tf(dw, w!("Segoe UI Variable Text"), hf * 0.0096, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER);
        let tf_mass = make_tf(dw, w!("Cascadia Mono"), hf * 0.0082, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_TEXT_ALIGNMENT_CENTER);

        let stroke_w = (hf * 0.00125).max(1.0);
        for el in &ELEMENTS_118 {
            let (u0, v0, u1, v1) = pt_cell_rect_uv(el.col, el.row);
            let x0 = u0 * wf + pad;
            let y0 = v0 * hf + pad;
            let x1 = u1 * wf - pad;
            let y1 = v1 * hf - pad;
            let cw_c = x1 - x0;
            let ch = y1 - y0;
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: x0, top: y0, right: x1, bottom: y1 },
                radiusX: rad,
                radiusY: rad,
            };
            let col_hex = PERIODIC_CATEGORIES[el.cat as usize].1;

            // Beveled dark frosted-slate glass gradient body
            fill_linear_rounded(
                rt,
                &rr,
                (x0, y0),
                (x0, y1),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0x172236, 0.94) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x0D1322, 0.96) },
                ],
            );
            // Soft ambient category glow inside top of capsule
            fill_radial_ellipse(
                rt,
                (x0 + x1) * 0.5,
                y0 + ch * 0.18,
                cw_c * 0.65,
                ch * 0.55,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(col_hex, 0.16) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(col_hex, 0.0) },
                ],
            );
            // Subtle glass rim + glowing top category indicator bar
            if let Ok(bd) = rt.CreateSolidColorBrush(&rgb_f(col_hex, 0.38), None) {
                rt.DrawRoundedRectangle(&rr, &bd, stroke_w, None);
            }
            let top_bar = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x0 + cw_c * 0.18,
                    top: y0 + ch * 0.045,
                    right: x1 - cw_c * 0.18,
                    bottom: y0 + ch * 0.095,
                },
                radiusX: ch * 0.025,
                radiusY: ch * 0.025,
            };
            if let Ok(tb) = rt.CreateSolidColorBrush(&rgb_f(col_hex, 0.95), None) {
                rt.FillRoundedRectangle(&top_bar, &tb);
            }

            if let Some(ref tf) = tf_z {
                draw_txt(rt, &el.z.to_string(), tf, D2D_RECT_F { left: x0 + cw_c * 0.09, top: y0 + ch * 0.10, right: x1 - cw_c * 0.08, bottom: y0 + ch * 0.31 }, rgb_f(col_hex, 0.96));
            }
            if let Some(ref tf) = tf_sym {
                draw_txt(rt, el.sym, tf, D2D_RECT_F { left: x0, top: y0 + ch * 0.21, right: x1, bottom: y0 + ch * 0.68 }, rgb_f(0xF6FAFF, 1.0));
            }
            if let Some(ref tf) = tf_name {
                draw_txt(rt, el.name, tf, D2D_RECT_F { left: x0 + cw_c * 0.03, top: y0 + ch * 0.63, right: x1 - cw_c * 0.03, bottom: y0 + ch * 0.82 }, rgb_f(0xB8CBE6, 0.90));
            }
            if let Some(ref tf) = tf_mass {
                draw_txt(rt, el.mass, tf, D2D_RECT_F { left: x0 + cw_c * 0.03, top: y0 + ch * 0.80, right: x1 - cw_c * 0.03, bottom: y1 - ch * 0.03 }, rgb_f(col_hex, 0.80));
            }
        }
    })?;

    // High-precision `960x540` cell metadata mask (`R = z`, `G = (cat + 1) * 16`, `B = col`)
    let (mw, mh) = (960u32, 540u32);
    let mut mask = vec![0u8; (mw * mh * 4) as usize];
    for py in 0..mh {
        let v = (py as f32 + 0.5) / (mh as f32);
        for px in 0..mw {
            let u = (px as f32 + 0.5) / (mw as f32);
            let idx = ((py * mw + px) * 4) as usize;
            mask[idx + 3] = 255;
            for el in &ELEMENTS_118 {
                let (u0, v0, u1, v1) = pt_cell_rect_uv(el.col, el.row);
                if u >= u0 && u <= u1 && v >= v0 && v <= v1 {
                    mask[idx] = el.z;
                    mask[idx + 1] = ((el.cat + 1) * 16).min(255);
                    mask[idx + 2] = ((el.col as u32 * 255) / 17) as u8;
                    break;
                }
            }
        }
    }
    Ok((art, w, h, mask, mw, mh))
}


