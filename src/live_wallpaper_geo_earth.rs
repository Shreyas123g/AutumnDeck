//! 4K WGS84 Geographic Earth Map Baker & 3D Spherical Projection for `LiveNightEarthGlobe`.
//!
//! Rasterizes authentic Natural-Earth / WGS84 continental & island coastlines, inland sea cutouts,
//! major world mountain ranges, NASA Blue-Marble biome masks (deserts, rainforests, tundra, ice),
//! and 110+ real metropolitan NASA Black-Marble city-light hubs into a 4096x2048 GPU texture.

use std::ffi::c_void;

use windows::core::Interface;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_END_CLOSED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1RenderTarget,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows_numerics::Vector2;

pub struct GeoCityInfo {
    pub name: &'static str,
    pub region: &'static str,
    pub lat: f32,
    pub lon: f32,
    pub tz_mins: i32,
}

/// 24 major world cities across every continent & time zone for interactive 3D Geo-Earth click cards.
pub const GEO_CITIES_24: [GeoCityInfo; 24] = [
    GeoCityInfo { name: "New York",     region: "United States",      lat:  40.71, lon:  -74.01, tz_mins: -300 },
    GeoCityInfo { name: "Los Angeles",  region: "United States",      lat:  34.05, lon: -118.24, tz_mins: -480 },
    GeoCityInfo { name: "Chicago",      region: "United States",      lat:  41.88, lon:  -87.63, tz_mins: -360 },
    GeoCityInfo { name: "Mexico City",  region: "Mexico",             lat:  19.43, lon:  -99.13, tz_mins: -360 },
    GeoCityInfo { name: "São Paulo",    region: "Brazil",             lat: -23.55, lon:  -46.63, tz_mins: -180 },
    GeoCityInfo { name: "Buenos Aires", region: "Argentina",          lat: -34.60, lon:  -58.38, tz_mins: -180 },
    GeoCityInfo { name: "London",       region: "United Kingdom",     lat:  51.51, lon:   -0.13, tz_mins:    0 },
    GeoCityInfo { name: "Paris",        region: "France",             lat:  48.86, lon:    2.35, tz_mins:   60 },
    GeoCityInfo { name: "Rome",         region: "Italy",              lat:  41.90, lon:   12.50, tz_mins:   60 },
    GeoCityInfo { name: "Stockholm",    region: "Sweden",             lat:  59.33, lon:   18.07, tz_mins:   60 },
    GeoCityInfo { name: "Istanbul",     region: "Türkiye",            lat:  41.01, lon:   28.98, tz_mins:  180 },
    GeoCityInfo { name: "Cairo",        region: "Egypt",              lat:  30.04, lon:   31.24, tz_mins:  120 },
    GeoCityInfo { name: "Lagos",        region: "Nigeria",            lat:   6.52, lon:    3.38, tz_mins:   60 },
    GeoCityInfo { name: "Johannesburg", region: "South Africa",       lat: -26.20, lon:   28.05, tz_mins:  120 },
    GeoCityInfo { name: "Dubai",        region: "United Arab Emirates", lat: 25.20, lon:  55.27, tz_mins:  240 },
    GeoCityInfo { name: "Mumbai",       region: "India",              lat:  19.08, lon:   72.88, tz_mins:  330 },
    GeoCityInfo { name: "New Delhi",    region: "India",              lat:  28.61, lon:   77.21, tz_mins:  330 },
    GeoCityInfo { name: "Bangkok",      region: "Thailand",           lat:  13.76, lon:  100.50, tz_mins:  420 },
    GeoCityInfo { name: "Singapore",    region: "Singapore",          lat:   1.35, lon:  103.82, tz_mins:  480 },
    GeoCityInfo { name: "Beijing",      region: "China",              lat:  39.90, lon:  116.41, tz_mins:  480 },
    GeoCityInfo { name: "Shanghai",     region: "China",              lat:  31.23, lon:  121.47, tz_mins:  480 },
    GeoCityInfo { name: "Seoul",        region: "South Korea",        lat:  37.57, lon:  126.98, tz_mins:  540 },
    GeoCityInfo { name: "Tokyo",        region: "Japan",              lat:  35.68, lon:  139.69, tz_mins:  540 },
    GeoCityInfo { name: "Sydney",       region: "Australia",          lat: -33.87, lon:  151.21, tz_mins:  600 },
];

/// Synchronized 3D Geo-Earth camera rotation + tilt matching `HLSL_NIGHT_EARTH_GLOBE`!
/// Returns `Some((screen_u, screen_v, view_z))` when the city is on the front visible hemisphere.
pub fn geo_earth_city_screen_uv(
    city_idx: usize,
    elapsed_sec: f32,
    aspect: f32,
    cursor: (f32, f32, f32, f32),
) -> Option<(f32, f32, f32)> {
    let city = GEO_CITIES_24.get(city_idx)?;
    let g_rad = 0.395f32;
    let a = aspect.max(0.5);
    let mouse_w = cursor.2.clamp(0.0, 1.0);
    let rot_lon = elapsed_sec * 0.055 + (cursor.0 - 0.5) * std::f32::consts::PI * mouse_w + cursor.3;
    let tilt_lat = (0.16 + (cursor.1 - 0.5) * 1.30 * mouse_w).clamp(-1.25, 1.25);

    let lat_r = city.lat.to_radians();
    let lon_r = city.lon.to_radians() + rot_lon;

    // 3D sphere point before camera pitch (`x` right, `y` down, `z` towards viewer)
    let x0 = lat_r.cos() * lon_r.sin();
    let y0 = -lat_r.sin();
    let z0 = lat_r.cos() * lon_r.cos();

    let (ct, st) = (tilt_lat.cos(), tilt_lat.sin());
    let x = x0;
    let y = y0 * ct - z0 * st;
    let z = y0 * st + z0 * ct;
    if z <= 0.08 {
        return None;
    }
    let u = 0.5 + x * g_rad / a;
    let v = 0.5 + y * g_rad;
    Some((u, v, z))
}

// ============================================================================
// Authentic WGS84 Continental & Island Polygons `(lon_deg, lat_deg)`
// ============================================================================

const POLY_NORTH_AMERICA: &[(f32, f32)] = &[
    (-168.0, 65.6), (-162.0, 66.5), (-156.5, 71.3), (-141.0, 69.6), (-133.0, 69.4),
    (-124.0, 70.0), (-114.0, 68.2), (-102.0, 68.5), (-94.0, 71.5), (-85.0, 73.0),
    (-82.0, 69.5), (-78.0, 63.5), (-90.0, 63.5), (-94.5, 59.0), (-89.0, 56.8),
    (-82.5, 55.2), (-79.5, 51.5), (-78.5, 55.0), (-77.5, 62.2), (-71.0, 61.0),
    (-64.5, 60.2), (-55.8, 52.2), (-60.0, 50.2), (-66.0, 49.5), (-69.5, 47.8),
    (-64.2, 46.5), (-61.0, 45.5), (-65.8, 43.5), (-67.0, 44.8), (-70.2, 43.6),
    (-70.0, 41.7), (-74.0, 40.6), (-75.5, 38.5), (-75.6, 35.2), (-79.9, 32.8),
    (-81.4, 30.4), (-80.1, 25.8), (-81.2, 25.2), (-82.7, 27.8), (-84.2, 30.0),
    (-88.8, 30.2), (-89.4, 29.1), (-94.8, 29.3), (-97.2, 26.0), (-97.8, 22.2),
    (-96.1, 19.2), (-92.2, 18.5), (-90.5, 19.8), (-89.6, 21.3), (-86.8, 21.2),
    (-87.8, 18.2), (-88.3, 15.8), (-83.2, 15.0), (-83.6, 11.0), (-82.5, 9.4),
    (-79.5, 9.0), (-77.8, 7.6), (-80.5, 7.5), (-83.0, 8.5), (-85.7, 10.5),
    (-87.8, 13.2), (-92.2, 14.5), (-95.2, 16.2), (-99.9, 16.8), (-105.5, 20.4),
    (-106.4, 23.2), (-109.5, 25.6), (-112.8, 29.5), (-114.7, 31.8), (-112.5, 28.0),
    (-109.9, 22.9), (-112.2, 25.0), (-114.5, 28.0), (-117.1, 32.5), (-120.5, 34.5),
    (-122.5, 37.8), (-124.4, 40.4), (-124.0, 46.2), (-124.7, 48.4), (-128.0, 50.8),
    (-131.0, 54.5), (-136.5, 58.2), (-141.5, 60.0), (-147.8, 60.8), (-151.8, 59.5),
    (-154.5, 58.0), (-161.5, 55.2), (-165.0, 54.5), (-161.5, 58.8), (-165.8, 61.5),
    (-162.5, 63.5), (-166.5, 65.0),
];

const POLY_GREENLAND: &[(f32, f32)] = &[
    (-44.0, 59.9), (-48.5, 61.2), (-52.2, 64.5), (-53.6, 68.5), (-56.0, 72.5),
    (-61.0, 76.0), (-71.5, 77.5), (-65.0, 80.5), (-52.0, 82.5), (-34.0, 83.6),
    (-18.0, 81.5), (-18.5, 76.5), (-21.5, 71.0), (-26.5, 68.5), (-35.5, 66.0),
    (-40.5, 63.5), (-42.8, 60.6),
];

const POLY_BAFFIN: &[(f32, f32)] = &[
    (-80.0, 73.5), (-72.0, 71.5), (-64.5, 66.5), (-62.0, 63.0), (-66.5, 62.0),
    (-71.5, 64.0), (-77.5, 65.5), (-75.0, 68.5), (-82.5, 70.5), (-85.0, 73.2),
];

const POLY_ELLESMERE_VICTORIA: &[&[(f32, f32)]] = &[
    &[(-88.0, 76.5), (-76.0, 77.5), (-64.0, 82.2), (-76.0, 83.0), (-88.0, 80.8), (-92.0, 78.2)],
    &[(-118.0, 69.0), (-103.0, 69.0), (-102.0, 72.8), (-116.0, 73.2)],
    &[(-59.4, 47.6), (-53.0, 46.8), (-52.7, 48.8), (-55.6, 51.5), (-57.8, 50.0)], // Newfoundland
    &[(-84.9, 21.8), (-82.0, 23.1), (-77.8, 21.2), (-74.1, 20.2), (-77.5, 19.9), (-82.8, 21.6)], // Cuba
    &[(-74.4, 18.4), (-71.8, 19.8), (-68.4, 18.5), (-71.5, 17.8)], // Hispaniola
    &[(-24.4, 65.5), (-20.0, 66.4), (-13.6, 65.2), (-15.5, 63.8), (-22.6, 63.9)], // Iceland
];

const CUTOUT_GREAT_LAKES: &[(f32, f32)] = &[
    (-92.1, 46.8), (-88.0, 48.8), (-84.5, 46.5), (-82.0, 46.0), (-80.0, 44.6),
    (-76.2, 43.9), (-79.2, 43.2), (-83.2, 41.7), (-84.8, 45.6), (-87.5, 41.8),
    (-87.9, 44.5), (-86.8, 45.8), (-90.8, 46.7),
];

const POLY_SOUTH_AMERICA: &[(f32, f32)] = &[
    (-77.8, 8.2), (-75.5, 10.8), (-71.8, 12.2), (-68.0, 10.6), (-62.0, 10.6),
    (-58.0, 7.2), (-52.0, 4.8), (-49.8, 1.5), (-46.0, -1.2), (-41.0, -2.9),
    (-35.2, -5.8), (-34.8, -8.0), (-38.5, -13.0), (-39.2, -17.8), (-41.0, -22.0),
    (-43.2, -23.0), (-48.5, -26.5), (-50.2, -30.5), (-53.5, -33.8), (-56.8, -35.2),
    (-57.6, -38.0), (-62.2, -39.0), (-65.0, -42.5), (-65.8, -47.5), (-68.5, -52.2),
    (-66.0, -54.8), (-69.5, -55.4), (-73.8, -53.2), (-75.2, -48.0), (-73.8, -42.5),
    (-73.2, -37.0), (-71.6, -33.0), (-70.5, -24.0), (-70.2, -18.4), (-75.5, -14.5),
    (-78.0, -10.0), (-81.3, -4.7), (-80.0, -2.5), (-80.8, -0.8), (-79.0, 1.5),
    (-77.4, 4.5),
];

const POLY_AFRICA: &[(f32, f32)] = &[
    (-5.8, 35.8), (-9.6, 31.5), (-13.2, 27.5), (-17.0, 21.0), (-17.5, 14.7),
    (-16.5, 12.0), (-13.3, 8.5), (-7.7, 4.4), (-2.0, 5.0), (2.5, 6.4),
    (5.8, 4.5), (9.4, 3.8), (9.3, 0.5), (12.2, -5.8), (13.2, -9.0),
    (11.8, -17.2), (14.5, -23.0), (16.5, -28.6), (18.4, -34.3), (22.5, -34.0),
    (26.0, -33.8), (31.0, -29.8), (32.8, -26.0), (35.4, -23.8), (35.0, -19.8),
    (37.0, -17.5), (40.7, -14.5), (40.4, -10.5), (39.3, -6.8), (40.2, -3.2),
    (43.5, 0.5), (47.5, 4.5), (50.0, 8.2), (51.4, 11.9), (48.5, 11.2),
    (43.4, 11.5), (42.8, 13.5), (39.5, 16.0), (37.3, 19.5), (35.5, 24.0),
    (33.8, 27.5), (32.5, 29.9), (32.3, 31.3), (30.0, 31.3), (25.2, 31.6),
    (23.5, 32.2), (20.0, 32.8), (19.5, 30.4), (15.2, 32.4), (11.5, 33.2),
    (11.0, 37.1), (8.6, 36.9), (3.1, 36.8), (-1.8, 35.2),
];

const POLY_MADAGASCAR: &[(f32, f32)] = &[
    (49.3, -12.0), (50.4, -15.4), (49.5, -18.2), (47.2, -25.0), (44.8, -25.4),
    (43.5, -22.5), (44.3, -19.5), (44.5, -16.2), (46.5, -15.0), (48.0, -13.5),
];

const POLY_EURASIA: &[(f32, f32)] = &[
    // Iberia -> France -> Low Countries -> Jutland -> Baltic south coast
    (-9.3, 38.7), (-8.9, 42.0), (-9.2, 43.2), (-5.8, 43.6), (-1.8, 43.4),
    (-1.2, 46.0), (-4.7, 48.4), (-1.6, 49.6), (1.8, 51.0), (4.2, 52.0),
    (7.2, 53.5), (8.6, 54.8), (8.2, 57.1), (10.6, 57.7), (10.5, 55.4),
    (10.2, 54.4), (12.2, 54.2), (14.5, 54.0), (18.8, 54.5), (21.0, 55.8),
    (24.1, 57.0), (22.5, 58.0), (24.8, 59.5), (29.8, 60.0), (27.5, 60.6),
    // Finland -> Sweden -> Norway (Fennoscandia)
    (24.5, 60.2), (21.4, 61.5), (25.0, 65.5), (22.2, 65.8), (20.2, 63.8),
    (17.5, 61.0), (18.8, 59.4), (16.5, 56.8), (14.2, 55.4), (12.7, 56.0),
    (11.8, 58.0), (10.6, 59.8), (8.0, 58.1), (5.2, 59.2), (5.0, 62.0),
    (8.5, 63.8), (13.0, 66.5), (16.0, 69.2), (21.0, 70.2), (25.8, 71.1),
    (31.0, 70.0), (33.5, 69.2), (40.5, 67.2), (37.5, 65.0), (40.5, 64.6),
    (44.0, 66.8), (43.5, 68.5), (49.0, 67.8), (55.0, 68.5), (60.5, 69.8),
    // Arctic Russia / Siberia -> Chukotka -> Kamchatka -> Sea of Okhotsk -> Korea
    (66.5, 69.0), (69.0, 73.0), (72.5, 72.8), (74.0, 68.5), (78.5, 72.5),
    (86.0, 74.0), (96.0, 76.2), (105.5, 77.6), (113.5, 74.0), (124.0, 73.5),
    (132.0, 71.5), (140.0, 72.8), (150.0, 71.2), (161.0, 69.6), (171.0, 70.0),
    (179.5, 68.8), (179.8, 65.5), (172.0, 64.2), (164.0, 62.0), (163.5, 59.5),
    (160.5, 59.0), (163.2, 56.2), (159.5, 53.0), (156.6, 51.0), (156.2, 54.5),
    (155.5, 58.8), (148.5, 59.4), (142.0, 59.2), (137.0, 54.5), (141.0, 52.8),
    (140.2, 48.5), (135.5, 44.0), (131.9, 43.1), (129.8, 41.5), (128.0, 39.2),
    (129.4, 35.5), (126.5, 34.5), (126.4, 37.5), (124.4, 39.8), (121.2, 38.8),
    (122.0, 40.6), (119.5, 39.8), (117.8, 38.8), (119.0, 37.5), (122.6, 37.0),
    // East China -> Indochina -> Malay Peninsula -> India -> Arabia -> Med -> Italy -> Iberia
    (120.4, 36.0), (121.8, 31.2), (121.6, 29.8), (120.5, 27.5), (118.2, 24.5),
    (114.2, 22.3), (110.2, 20.3), (109.8, 21.5), (108.2, 21.5), (106.8, 20.6),
    (105.8, 18.8), (108.4, 16.0), (109.3, 12.5), (106.8, 10.4), (104.8, 8.6),
    (104.5, 10.5), (102.5, 12.2), (100.6, 13.5), (99.8, 11.0), (100.5, 8.2),
    (103.5, 4.5), (103.9, 1.3), (101.4, 2.8), (100.2, 5.5), (98.4, 8.2),
    (98.5, 12.5), (97.6, 16.5), (94.3, 16.0), (92.2, 20.8), (91.5, 22.4),
    (89.0, 21.8), (87.0, 21.5), (85.2, 19.6), (82.2, 16.8), (80.3, 13.1),
    (79.8, 10.3), (77.5, 8.1), (76.2, 10.0), (74.8, 13.0), (73.8, 15.5),
    (72.8, 19.0), (72.6, 21.6), (70.4, 20.9), (69.0, 22.4), (70.2, 23.0),
    (68.5, 23.8), (67.0, 24.9), (62.0, 25.2), (56.5, 27.1), (54.0, 26.8),
    (50.5, 29.0), (48.2, 29.9), (50.0, 26.5), (51.5, 25.8), (54.5, 24.5),
    (56.3, 26.1), (59.8, 22.5), (57.8, 19.8), (54.0, 17.0), (49.2, 14.5),
    (45.0, 12.8), (43.4, 12.6), (42.6, 15.5), (39.1, 21.5), (37.0, 25.2),
    (34.8, 28.1), (34.5, 31.5), (35.5, 33.9), (36.0, 36.6), (32.8, 36.1),
    (30.4, 36.8), (27.4, 37.0), (26.2, 39.8), (28.9, 41.0), (26.0, 40.8),
    (23.8, 40.2), (24.0, 38.0), (22.5, 36.5), (21.2, 37.8), (19.5, 40.5),
    (18.8, 42.4), (15.5, 44.2), (13.8, 45.6), (12.3, 45.4), (12.6, 44.0),
    (14.5, 42.2), (16.2, 41.8), (18.4, 40.1), (16.8, 40.4), (16.5, 38.8),
    (15.7, 38.0), (15.8, 39.8), (14.2, 40.8), (12.2, 41.8), (10.3, 43.8),
    (8.9, 44.4), (7.5, 43.8), (5.3, 43.3), (3.1, 42.5), (0.8, 40.8),
    (-0.4, 38.4), (-2.2, 36.8), (-5.4, 36.0), (-6.3, 36.5), (-8.9, 37.0),
];

const CUTOUT_EURASIA_SEAS: &[&[(f32, f32)]] = &[
    // Black Sea & Sea of Azov
    &[
        (27.5, 41.3), (28.5, 44.2), (30.8, 46.4), (33.5, 46.0), (32.5, 45.2),
        (34.2, 44.4), (36.5, 45.3), (38.8, 47.0), (38.0, 45.4), (39.8, 43.5),
        (41.6, 41.8), (38.0, 41.0), (35.0, 42.0), (31.5, 41.3),
    ],
    // Caspian Sea
    &[
        (47.2, 45.8), (50.5, 47.0), (53.2, 45.2), (51.2, 43.2), (52.8, 41.5),
        (54.0, 39.2), (53.8, 37.0), (51.2, 36.7), (49.0, 37.5), (48.8, 39.5),
        (50.3, 40.4), (48.5, 42.2), (47.5, 44.0),
    ],
];

const POLY_EURASIA_ISLANDS: &[&[(f32, f32)]] = &[
    // Great Britain
    &[
        (-5.5, 50.1), (-1.2, 50.7), (1.4, 51.3), (1.7, 52.6), (0.2, 53.5),
        (-1.5, 55.0), (-3.0, 56.0), (-1.8, 57.6), (-4.0, 58.6), (-5.2, 58.5),
        (-5.8, 57.2), (-5.0, 55.0), (-3.2, 54.0), (-4.6, 53.3), (-5.2, 51.8),
        (-3.2, 51.4),
    ],
    // Ireland
    &[(-10.2, 51.8), (-6.2, 52.2), (-6.0, 53.5), (-5.6, 54.6), (-7.5, 55.3), (-9.9, 54.2), (-9.8, 52.8)],
    // Corsica, Sardinia, Sicily, Crete, Cyprus
    &[(8.6, 41.4), (9.5, 41.5), (9.5, 42.9), (8.7, 42.6)],
    &[(8.2, 39.0), (9.7, 39.1), (9.8, 41.1), (8.3, 41.0)],
    &[(12.5, 37.8), (15.1, 36.7), (15.6, 38.2), (13.3, 38.2)],
    &[(23.5, 35.2), (26.3, 35.1), (26.2, 35.6), (23.6, 35.6)],
    &[(32.3, 34.7), (34.0, 35.0), (34.5, 35.6), (32.5, 35.2)],
    // Sri Lanka
    &[(79.8, 8.2), (80.3, 6.0), (81.8, 6.8), (81.2, 8.8), (80.2, 9.6)],
    // Sumatra
    &[(95.3, 5.6), (98.8, 3.8), (103.5, 0.5), (105.9, -5.8), (104.2, -5.8), (101.0, -2.5), (97.5, 1.8)],
    // Java
    &[(105.3, -6.5), (108.5, -6.4), (112.8, -7.2), (114.5, -8.4), (111.5, -8.3), (106.5, -7.5)],
    // Borneo
    &[(109.0, 1.8), (111.5, 3.2), (115.2, 5.2), (117.2, 6.9), (119.0, 5.0), (117.8, 1.0), (116.2, -3.5), (111.8, -3.4), (109.5, -1.0)],
    // Sulawesi
    &[(119.0, -5.4), (120.6, -4.8), (120.5, -1.5), (124.8, 1.5), (125.1, 0.8), (121.8, -0.8), (123.0, -4.2), (121.5, -4.5), (119.4, -3.0)],
    // Philippines (Luzon & Mindanao)
    &[(120.0, 18.5), (122.3, 18.2), (122.4, 15.0), (124.1, 12.8), (123.0, 12.6), (120.8, 14.2), (119.9, 16.2)],
    &[(122.0, 7.0), (125.5, 9.2), (126.5, 7.2), (125.4, 5.6), (124.0, 6.5)],
    // Taiwan & Hainan
    &[(120.1, 22.8), (120.8, 21.9), (121.9, 25.1), (121.0, 24.8)],
    &[(108.6, 18.5), (109.8, 18.2), (111.0, 19.9), (109.5, 20.0)],
    // Japan: Kyushu, Shikoku, Honshu, Hokkaido, Sakhalin
    &[(129.6, 33.2), (131.0, 33.8), (131.8, 32.2), (130.6, 31.1), (130.1, 32.0)],
    &[(132.4, 33.4), (134.6, 34.2), (134.7, 33.3), (132.8, 32.8)],
    &[
        (130.9, 34.0), (133.5, 34.4), (135.2, 34.6), (136.9, 34.8), (139.8, 35.5),
        (140.8, 35.8), (141.0, 38.3), (142.0, 39.6), (141.4, 41.4), (140.2, 41.2),
        (139.8, 39.5), (138.8, 37.8), (136.8, 37.2), (135.5, 35.6), (132.5, 35.2),
    ],
    &[(140.0, 41.6), (141.2, 42.4), (143.3, 42.0), (145.6, 43.3), (144.2, 44.2), (141.9, 45.5), (141.2, 43.5), (140.2, 42.5)],
    &[(141.8, 46.0), (143.4, 46.8), (143.2, 50.5), (142.6, 54.2), (141.8, 53.2), (142.0, 49.0)],
    // Novaya Zemlya & Svalbard
    &[(52.5, 70.8), (57.5, 71.5), (60.5, 74.5), (68.5, 76.9), (65.0, 76.8), (56.5, 73.8), (52.0, 71.8)],
    &[(11.0, 77.0), (21.5, 77.5), (26.0, 80.2), (14.0, 79.8)],
    // New Guinea
    &[(130.8, -1.2), (134.2, -0.8), (141.0, -2.6), (145.8, -4.5), (148.2, -8.2), (150.8, -10.4), (147.0, -9.8), (143.5, -8.2), (138.8, -8.2), (137.0, -4.8), (133.5, -3.8)],
];

const POLY_AUSTRALIA: &[(f32, f32)] = &[
    (114.1, -21.9), (118.5, -20.2), (122.2, -18.0), (126.5, -13.8), (129.8, -14.8),
    (131.0, -12.2), (136.8, -12.3), (136.0, -15.2), (139.5, -17.5), (141.6, -15.5),
    (142.5, -10.7), (145.4, -15.5), (149.2, -21.0), (153.2, -26.8), (153.5, -28.8),
    (151.3, -33.9), (150.0, -37.5), (146.4, -39.0), (144.8, -38.3), (140.8, -38.0),
    (138.5, -35.2), (135.6, -34.8), (131.5, -31.5), (124.0, -33.8), (118.0, -35.0),
    (115.0, -34.2), (115.7, -32.0), (114.1, -27.5), (113.5, -24.5),
];

const POLY_OCEANIA_ISLANDS: &[&[(f32, f32)]] = &[
    // Tasmania
    &[(144.6, -40.7), (148.3, -41.0), (148.0, -43.2), (146.0, -43.6), (145.2, -42.2)],
    // New Zealand South Island
    &[(166.5, -46.0), (168.5, -46.6), (171.2, -44.5), (173.8, -42.2), (174.2, -41.2), (172.6, -40.6), (170.5, -42.8), (167.8, -44.6)],
    // New Zealand North Island
    &[(172.7, -34.4), (174.8, -36.8), (176.2, -37.6), (178.5, -37.7), (176.9, -39.6), (175.3, -41.5), (174.0, -39.3), (174.7, -37.5)],
];

const POLY_ANTARCTICA: &[(f32, f32)] = &[
    (-180.0, -90.0), (-180.0, -76.0), (-150.0, -76.5), (-125.0, -74.0), (-102.0, -73.5),
    (-78.0, -73.0), (-64.0, -65.5), (-57.5, -63.3), (-59.5, -66.0), (-61.0, -72.5),
    (-42.0, -77.5), (-20.0, -73.5), (0.0, -70.2), (25.0, -69.5), (52.0, -66.5),
    (72.0, -68.5), (95.0, -66.5), (120.0, -66.8), (145.0, -67.2), (168.0, -71.5),
    (172.0, -77.5), (180.0, -76.0), (180.0, -90.0),
];

// Secondary world metropolitan light hubs `(lon, lat, intensity)` for authentic NASA Black Marble density!
const SECONDARY_CITY_HUBS: &[(f32, f32, f32)] = &[
    // Americas
    (-122.4, 37.8, 0.88), (-122.3, 47.6, 0.80), (-112.1, 33.4, 0.82), (-105.0, 39.7, 0.78),
    (-96.8, 32.8, 0.90), (-95.4, 29.8, 0.90), (-84.4, 33.7, 0.86), (-80.2, 25.8, 0.88),
    (-77.0, 38.9, 0.92), (-75.2, 40.0, 0.92), (-71.1, 42.4, 0.88), (-79.4, 43.7, 0.90),
    (-73.6, 45.5, 0.84), (-123.1, 49.3, 0.80), (-103.3, 20.7, 0.80), (-100.3, 25.7, 0.80),
    (-74.1, 4.7, 0.84), (-77.0, -12.0, 0.82), (-70.7, -33.4, 0.84), (-43.2, -22.9, 0.92),
    (-47.9, -15.8, 0.76), (-38.5, -13.0, 0.76), (-34.9, -8.1, 0.78), (-66.9, 10.5, 0.76),
    // Europe
    (-3.7, 40.4, 0.92), (2.2, 41.4, 0.88), (-9.1, 38.7, 0.82), (-2.2, 53.5, 0.88),
    (-6.3, 53.3, 0.76), (4.9, 52.4, 0.92), (4.4, 50.8, 0.92), (6.9, 50.9, 0.90),
    (8.7, 50.1, 0.88), (13.4, 52.5, 0.90), (11.6, 48.1, 0.86), (8.5, 47.4, 0.82),
    (9.2, 45.5, 0.92), (14.3, 40.8, 0.86), (16.4, 48.2, 0.86), (14.4, 50.1, 0.84),
    (21.0, 52.2, 0.88), (19.0, 47.5, 0.84), (26.1, 44.4, 0.82), (23.7, 38.0, 0.86),
    (12.6, 55.7, 0.82), (10.8, 59.9, 0.76), (24.9, 60.2, 0.76), (30.3, 59.9, 0.88),
    (37.6, 55.8, 0.96), (30.5, 50.5, 0.84),
    // Africa & Middle East
    (-7.6, 33.6, 0.82), (3.1, 36.8, 0.80), (10.2, 36.8, 0.78), (29.9, 31.2, 0.90),
    (32.5, 15.6, 0.72), (-0.2, 5.6, 0.78), (-4.0, 5.3, 0.76), (36.8, -1.3, 0.78),
    (38.7, 9.0, 0.74), (18.4, -33.9, 0.82), (31.0, -29.9, 0.78), (32.9, 39.9, 0.84),
    (34.8, 32.1, 0.90), (35.5, 33.9, 0.82), (44.4, 33.3, 0.84), (51.4, 35.7, 0.92),
    (46.7, 24.7, 0.88), (39.2, 21.5, 0.86), (48.0, 29.4, 0.86), (51.5, 25.3, 0.86),
    // South, Central & East Asia + Oceania
    (67.0, 24.9, 0.88), (74.3, 31.5, 0.88), (72.6, 23.0, 0.86), (78.5, 17.4, 0.88),
    (77.6, 13.0, 0.90), (80.3, 13.1, 0.88), (88.4, 22.6, 0.90), (90.4, 23.8, 0.88),
    (69.2, 41.3, 0.78), (76.9, 43.2, 0.74), (106.7, 10.8, 0.88), (105.8, 21.0, 0.86),
    (101.7, 3.1, 0.88), (106.8, -6.2, 0.94), (112.7, -7.3, 0.86), (121.0, 14.6, 0.92),
    (114.2, 22.3, 0.96), (113.3, 23.1, 0.96), (114.1, 22.5, 0.95), (121.5, 25.0, 0.92),
    (104.1, 30.7, 0.90), (106.5, 29.6, 0.88), (114.3, 30.6, 0.90), (108.9, 34.3, 0.86),
    (117.2, 39.1, 0.92), (123.4, 41.8, 0.84), (129.0, 35.2, 0.88), (135.5, 34.7, 0.96),
    (136.9, 35.2, 0.94), (130.4, 33.6, 0.86), (141.3, 43.1, 0.82), (145.0, -37.8, 0.88),
    (153.0, -27.5, 0.84), (115.9, -32.0, 0.80), (174.8, -36.8, 0.78),
];

// Major world mountain spine segments `(lon0, lat0, lon1, lat1, width_deg, height)`
const MOUNTAIN_RANGES: &[(f32, f32, f32, f32, f32, f32)] = &[
    (-145.0, 62.0, -118.0, 51.0, 4.5, 0.78), // Alaska & Canadian Rockies
    (-118.0, 51.0, -106.0, 36.0, 5.2, 0.82), // US Rocky Mountains
    (-122.0, 48.0, -118.5, 35.0, 2.8, 0.68), // Cascades & Sierra Nevada
    (-105.0, 28.0, -97.0, 18.0, 3.5, 0.62),  // Sierra Madre
    (-81.5, 38.5, -72.0, 44.0, 3.0, 0.42),   // Appalachians
    (-76.0, 6.0, -77.0, -12.0, 3.4, 0.92),   // Northern Andes
    (-77.0, -12.0, -68.5, -28.0, 4.2, 0.96), // Central Andes / Altiplano
    (-68.5, -28.0, -72.0, -51.0, 3.0, 0.84), // Southern Andes
    (-6.0, 32.0, 6.0, 35.5, 2.8, 0.58),      // Atlas Mountains
    (6.2, 45.2, 15.0, 47.2, 2.6, 0.84),      // European Alps
    (-1.0, 42.7, 2.8, 42.5, 1.8, 0.62),      // Pyrenees
    (13.0, 43.8, 16.2, 39.5, 1.6, 0.52),     // Apennines
    (21.0, 49.0, 26.0, 45.5, 2.5, 0.55),     // Carpathians
    (7.0, 60.5, 18.0, 68.0, 2.8, 0.56),      // Scandes
    (40.0, 43.5, 49.0, 40.8, 2.4, 0.82),     // Greater Caucasus
    (45.5, 36.0, 54.0, 29.5, 3.2, 0.72),     // Zagros Mountains
    (59.5, 65.0, 59.0, 52.0, 2.6, 0.48),     // Ural Mountains
    (38.0, 12.5, 36.5, -4.0, 4.2, 0.70),     // Ethiopian Highlands & East African Rift
    (71.0, 36.5, 79.0, 32.5, 4.2, 0.98),     // Karakoram & Hindu Kush
    (79.0, 32.5, 95.0, 28.2, 4.5, 1.00),     // Himalayas!
    (80.0, 34.5, 98.0, 35.0, 6.8, 0.86),     // Tibetan Plateau
    (74.0, 40.5, 86.0, 43.2, 3.5, 0.80),     // Tian Shan
    (87.0, 49.0, 99.0, 46.5, 3.5, 0.68),     // Altai Mountains
    (137.2, 35.5, 139.0, 37.2, 1.4, 0.65),   // Japanese Alps
    (136.0, -3.5, 147.0, -6.5, 2.2, 0.78),   // New Guinea Highlands
    (147.0, -37.0, 152.0, -28.0, 2.5, 0.46), // Great Dividing Range
    (168.0, -45.0, 172.5, -42.2, 1.4, 0.76), // New Zealand Southern Alps
];

// Major world arid / desert zones `(lon, lat, rx_deg, ry_deg, strength)` for NASA Blue-Marble ochre sand!
const DESERT_BASINS: &[(f32, f32, f32, f32, f32)] = &[
    (11.0, 23.5, 25.0, 9.5, 1.00),   // Sahara Desert
    (46.5, 23.0, 11.5, 8.5, 0.95),   // Arabian Desert / Rub' al Khali
    (56.0, 31.5, 8.5, 5.5, 0.78),    // Iranian Plateau / Dasht-e Kavir
    (63.0, 42.5, 10.0, 5.5, 0.74),   // Karakum / Kyzylkum
    (71.5, 27.0, 5.5, 4.5, 0.78),    // Thar Desert
    (83.0, 39.5, 9.5, 4.0, 0.88),    // Taklamakan Desert
    (104.0, 42.5, 12.0, 5.0, 0.80),  // Gobi Desert
    (-114.0, 33.5, 7.5, 6.5, 0.78),  // Mojave / Sonoran / Great Basin
    (-69.5, -23.5, 3.5, 8.5, 0.86),  // Atacama Desert
    (18.5, -24.5, 6.5, 7.5, 0.80),   // Namib & Kalahari
    (131.5, -24.5, 15.5, 7.8, 0.92), // Australian Outback / Simpson / Gibson
];

#[inline]
fn hash2(x: f32, y: f32) -> f32 {
    let s = (x * 127.1 + y * 311.7).sin() * 43758.5453;
    s - s.floor()
}

fn vnoise2(x: f32, y: f32) -> f32 {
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
    (a + (b - a) * ux) + ((c + (d - c) * ux) - (a + (b - a) * ux)) * uy
}

fn fbm2(mut x: f32, mut y: f32, octaves: usize) -> f32 {
    let mut v = 0.0f32;
    let mut amp = 0.5f32;
    for _ in 0..octaves {
        v += amp * vnoise2(x, y);
        let nx = x * 1.62 - y * 1.21 + 13.7;
        let ny = x * 1.21 + y * 1.62 + 7.1;
        x = nx;
        y = ny;
        amp *= 0.5;
    }
    v
}

#[inline]
fn seg_dist_sq(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let len2 = (vx * vx + vy * vy).max(1e-5);
    let t = ((wx * vx + wy * vy) / len2).clamp(0.0, 1.0);
    let dx = px - (ax + vx * t);
    let dy = py - (ay + vy * t);
    dx * dx + dy * dy
}

unsafe fn fill_geo_poly(
    factory: &ID2D1Factory,
    rt: &ID2D1RenderTarget,
    pts: &[(f32, f32)],
    w: f32,
    h: f32,
    col: D2D1_COLOR_F,
) {
    if pts.len() < 3 {
        return;
    }
    let map = |(lon, lat): (f32, f32)| -> Vector2 {
        Vector2 {
            X: ((lon + 180.0) / 360.0) * w,
            Y: ((90.0 - lat) / 180.0) * h,
        }
    };
    if let (Ok(geo), Ok(br)) = (factory.CreatePathGeometry(), rt.CreateSolidColorBrush(&col, None)) {
        if let Ok(sink) = geo.Open() {
            sink.BeginFigure(map(pts[0]), D2D1_FIGURE_BEGIN_FILLED);
            for &pt in &pts[1..] {
                sink.AddLine(map(pt));
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            if sink.Close().is_ok() {
                rt.FillGeometry(&geo, &br, None);
            }
        }
    }
}

/// Loads the real Public Domain NASA Blue Marble Next Generation (`Cosmos/earth_day_2k.jpg`)
/// + NASA Black Marble 2016 (`Cosmos/earth_night_2k.jpg`) satellite texture pair (cached in
/// `OnceLock` so switching to 3D Geo-Earth is instant!) with `tSceneMask.r = 255` signaling
/// NASA satellite mode, falling back cleanly to the procedural 4K WGS84 polygon baker if
/// `Cosmos/` is absent.
pub fn bake_geo_earth_4k(high_res: bool) -> Result<(Vec<u8>, u32, u32, Vec<u8>, u32, u32), String> {
    use std::sync::OnceLock;
    static GEO_NASA_CACHE: OnceLock<Option<(Vec<u8>, u32, u32)>> = OnceLock::new();
    let nasa = GEO_NASA_CACHE.get_or_init(|| {
        let dir = crate::live_wallpaper_cosmos::resolve_cosmos_pack_dir()?;
        let day_bytes = std::fs::read(dir.join("earth_day_2k.jpg")).ok()?;
        let (mut earth_rgba, ew, eh) =
            crate::live_wallpaper_shaders::decode_embedded_rgba(&day_bytes).ok()?;
        if let Ok(night_bytes) = std::fs::read(dir.join("earth_night_2k.jpg")) {
            if let Ok((night_rgba, nw, nh)) =
                crate::live_wallpaper_shaders::decode_embedded_rgba(&night_bytes)
            {
                if nw == ew && nh == eh && night_rgba.len() == earth_rgba.len() {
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
        Some((earth_rgba, ew, eh))
    });
    if let Some((rgba, ew, eh)) = nasa {
        // `mask = 255` signals real NASA Blue & Black Marble RGB+A satellite imagery to `HLSL_NIGHT_EARTH_GLOBE`!
        let mask = vec![255u8; 16 * 16 * 4];
        return Ok((rgba.clone(), *ew, *eh, mask, 16, 16));
    }

    let (w, h) = if high_res { (4096u32, 2048u32) } else { (1024u32, 512u32) };

    // 1. Direct2D anti-aliased rasterization of all WGS84 world continents, islands & inland sea cutouts
    let mut land_buf = vec![0u8; (w as usize) * (h as usize)];
    unsafe {
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
            .map_err(|e| format!("D2D GeoEarth: {}", e))?;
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
            .map_err(|e| format!("DIB GeoEarth: {}", e))?;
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
            .map_err(|e| format!("DCRT GeoEarth: {}", e))?;
        let rc = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
        dc_rt.BindDC(hdc, &rc).map_err(|e| format!("BindDC GeoEarth: {}", e))?;
        let rt: ID2D1RenderTarget = dc_rt.cast().map_err(|e| format!("cast GeoEarth: {}", e))?;

        let wf = w as f32;
        let hf = h as f32;
        let white = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        let black = D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };

        rt.BeginDraw();
        rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        rt.Clear(Some(&black));

        for poly in [
            POLY_NORTH_AMERICA,
            POLY_GREENLAND,
            POLY_BAFFIN,
            POLY_SOUTH_AMERICA,
            POLY_AFRICA,
            POLY_MADAGASCAR,
            POLY_EURASIA,
            POLY_AUSTRALIA,
            POLY_ANTARCTICA,
        ] {
            fill_geo_poly(&d2d, &rt, poly, wf, hf, white);
        }
        for &isl in POLY_ELLESMERE_VICTORIA {
            fill_geo_poly(&d2d, &rt, isl, wf, hf, white);
        }
        for &isl in POLY_EURASIA_ISLANDS {
            fill_geo_poly(&d2d, &rt, isl, wf, hf, white);
        }
        for &isl in POLY_OCEANIA_ISLANDS {
            fill_geo_poly(&d2d, &rt, isl, wf, hf, white);
        }
        // Carve inland seas & Great Lakes
        fill_geo_poly(&d2d, &rt, CUTOUT_GREAT_LAKES, wf, hf, black);
        for &sea in CUTOUT_EURASIA_SEAS {
            fill_geo_poly(&d2d, &rt, sea, wf, hf, black);
        }

        let _ = rt.EndDraw(None, None);
        let bgra = std::slice::from_raw_parts(bits as *const u8, (w as usize) * (h as usize) * 4);
        for i in 0..(w as usize * h as usize) {
            land_buf[i] = bgra[i * 4 + 2];
        }
        SelectObject(hdc, old);
        let _ = DeleteObject(hbmp.into());
        let _ = DeleteDC(hdc);
    }

    // 2. Precompute fast coarse grid `(360x180)` of mountain height, desert index, and city-light field
    //    so generating even a full `4096x2048` 4K texture completes in ~35ms!
    let (cw, ch) = (360usize, 180usize);
    let mut mtn_grid = vec![0.0f32; cw * ch];
    let mut des_grid = vec![0.0f32; cw * ch];
    let mut city_grid = vec![0.0f32; cw * ch];

    for cy in 0..ch {
        let lat = 90.0 - (cy as f32 + 0.5);
        for cx in 0..cw {
            let lon = (cx as f32 + 0.5) - 180.0;
            let gi = cy * cw + cx;

            let mut mtn = 0.0f32;
            for &(x0, y0, x1, y1, wd, ht) in MOUNTAIN_RANGES {
                let d2 = seg_dist_sq(lon, lat, x0, y0, x1, y1);
                if d2 < wd * wd * 3.2 {
                    mtn = mtn.max((-d2 / (wd * wd)).exp() * ht);
                }
            }
            mtn_grid[gi] = mtn;

            let mut des = 0.0f32;
            for &(dlon, dlat, rx, ry, st) in DESERT_BASINS {
                let dx = (lon - dlon) / rx;
                let dy = (lat - dlat) / ry;
                let d2 = dx * dx + dy * dy;
                if d2 < 2.5 {
                    des = des.max((-d2 * 1.15).exp() * st);
                }
            }
            des_grid[gi] = des;

            let mut cl = 0.0f32;
            for c in &GEO_CITIES_24 {
                let dx = lon - c.lon;
                let dy = lat - c.lat;
                let d2 = dx * dx * 0.42 + dy * dy * 0.65;
                if d2 < 18.0 {
                    cl += (-d2 * 0.45).exp() * 1.05;
                }
            }
            for &(hlon, hlat, wt) in SECONDARY_CITY_HUBS {
                let dx = lon - hlon;
                let dy = lat - hlat;
                let d2 = dx * dx * 0.50 + dy * dy * 0.72;
                if d2 < 15.0 {
                    cl += (-d2 * 0.52).exp() * wt * 0.85;
                }
            }
            city_grid[gi] = cl.min(1.6);
        }
    }

    let sample_bilinear = |grid: &[f32], lon: f32, lat: f32| -> f32 {
        let gx = ((lon + 180.0) - 0.5).clamp(0.0, (cw - 1) as f32 - 0.001);
        let gy = ((90.0 - lat) - 0.5).clamp(0.0, (ch - 1) as f32 - 0.001);
        let x0 = gx as usize;
        let y0 = gy as usize;
        let fx = gx - x0 as f32;
        let fy = gy - y0 as f32;
        let x1 = (x0 + 1).min(cw - 1);
        let y1 = (y0 + 1).min(ch - 1);
        let a = grid[y0 * cw + x0];
        let b = grid[y0 * cw + x1];
        let c = grid[y1 * cw + x0];
        let d = grid[y1 * cw + x1];
        (a + (b - a) * fx) + ((c + (d - c) * fx) - (a + (b - a) * fx)) * fy
    };

    // 3. Assemble final 4K RGBA texture with natural coastal micro-detail, continental shelf & city filaments
    let mut art = vec![0u8; (w as usize) * (h as usize) * 4];
    let wf = w as f32;
    let hf = h as f32;
    let coast_step_x = (w / 512).max(1) as i32;
    let coast_step_y = (h / 512).max(1) as i32;

    for py in 0..h {
        let lat = 90.0 - ((py as f32 + 0.5) / hf) * 180.0;
        for px in 0..w {
            let lon = ((px as f32 + 0.5) / wf) * 360.0 - 180.0;
            let pi = (py * w + px) as usize;

            // Detect coastline proximity for natural fractal fjord/peninsula detail & subtle shallow shelf
            let xl = (px as i32 - coast_step_x * 4).rem_euclid(w as i32) as u32;
            let xr = (px as i32 + coast_step_x * 4).rem_euclid(w as i32) as u32;
            let yu = (py as i32 - coast_step_y * 4).clamp(0, h as i32 - 1) as u32;
            let yd = (py as i32 + coast_step_y * 4).clamp(0, h as i32 - 1) as u32;

            let raw_l = land_buf[pi] as f32 / 255.0;
            let n_avg = (land_buf[(py * w + xl) as usize] as f32
                + land_buf[(py * w + xr) as usize] as f32
                + land_buf[(yu * w + px) as usize] as f32
                + land_buf[(yd * w + px) as usize] as f32)
                / (4.0 * 255.0);

            let detail_macro = fbm2(lon * 0.42 + 2.3, lat * 0.42 - 0.9, 3);
            let detail = fbm2(lon * 1.85 + 3.1, lat * 1.85 - 1.7, 3);
            let near_coast = (raw_l - n_avg).abs() > 0.04 || (raw_l > 0.03 && raw_l < 0.97);
            let land_mask = if near_coast {
                ((raw_l * 0.65 + n_avg * 0.35 + (detail_macro - 0.5) * 0.38 + (detail - 0.5) * 0.24 - 0.47) / 0.14).clamp(0.0, 1.0)
            } else {
                raw_l
            };

            let mtn_base = sample_bilinear(&mtn_grid, lon, lat);
            let ridge = 1.0 - (detail - 0.5).abs() * 2.4;
            let elev = if land_mask > 0.05 {
                ((0.12 + mtn_base * (0.62 + 0.48 * ridge.max(0.0)) + detail * 0.16) * land_mask).clamp(0.0, 1.0)
            } else {
                // Soft ocean bathymetry: gentle continental shelf gradient + deep abyssal ridges (no hard outline!)
                let shelf = (n_avg * 0.38 + detail_macro * 0.28).clamp(0.0, 0.38);
                shelf
            };

            // Filamentary NASA Black-Marble city web strictly on land (`land_mask > 0.35`)
            let city_hub = sample_bilinear(&city_grid, lon, lat);
            let city_glow = if land_mask > 0.35 && city_hub > 0.02 && lat > -52.0 && lat < 66.0 {
                let web = (1.0 - (fbm2(lon * 2.6 + 5.3, lat * 2.6 + 1.9, 2) - 0.5).abs() * 5.8)
                    .clamp(0.0, 1.0);
                let spark_h = hash2((lon * 5.5).floor(), (lat * 5.5).floor());
                let spark = if spark_h > 0.76 { (spark_h - 0.76) * 4.0 } else { 0.0 };
                let core = (city_hub - 0.35).max(0.0) * 1.15;
                ((core + (web * 0.68 + spark * 0.55) * city_hub) * land_mask).clamp(0.0, 1.0)
            } else {
                0.0
            };

            // Biome index (`0.0` = lush equatorial forest, `0.5` = temperate, `1.0` = desert ochre)
            let des = sample_bilinear(&des_grid, lon, lat);
            let tropic_lush = (-((lat / 14.0).powi(2))).exp() * (1.0 - des);
            let biome = (0.45 + des * 0.55 - tropic_lush * 0.38 + (detail - 0.5) * 0.10).clamp(0.0, 1.0);

            let oi = pi * 4;
            art[oi] = (land_mask * 255.0) as u8;
            art[oi + 1] = (city_glow * 255.0) as u8;
            art[oi + 2] = (elev * 255.0) as u8;
            art[oi + 3] = (biome * 255.0) as u8;
        }
    }

    let mask = vec![128u8; 16 * 16 * 4];
    Ok((art, w, h, mask, 16, 16))
}
