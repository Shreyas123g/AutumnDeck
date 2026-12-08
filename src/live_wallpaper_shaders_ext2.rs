//! Cinema-Grade Ultra-Detailed HLSL Shaders — Group B (Themes 15–27).

use crate::config::LiveWallpaperTheme;

pub fn ext2_theme_shader_spec(
    theme: LiveWallpaperTheme,
) -> Option<(&'static str, bool, u32, u32)> {
    match theme {
        LiveWallpaperTheme::PixelNeonAlley => Some((HLSL_PIXEL_NEON_ALLEY, false, 6, 1)),
        LiveWallpaperTheme::ForgedCarbonTitanium => Some((HLSL_FORGED_CARBON, false, 4, 1)),
        LiveWallpaperTheme::NoirRooftopSearchlight => Some((HLSL_NOIR_SEARCHLIGHT, false, 6, 1)),
        LiveWallpaperTheme::CathedralRoseWindow => Some((HLSL_CATHEDRAL_ROSE, false, 4, 1)),
        LiveWallpaperTheme::FloatingSkyIslands => Some((HLSL_FLOATING_ISLANDS, false, 6, 1)),
        LiveWallpaperTheme::MatteClayLavaLamp => Some((HLSL_CLAY_LAVA_LAMP, false, 6, 1)),
        LiveWallpaperTheme::CampfireWoodsMist => Some((HLSL_CAMPFIRE_WOODS, false, 6, 1)),
        LiveWallpaperTheme::MidnightKonbiniWindow => Some((HLSL_MIDNIGHT_KONBINI, false, 8, 1)),
        LiveWallpaperTheme::SubmarinePortholeTrench => Some((HLSL_SUBMARINE_PORTHOLE, false, 6, 1)),
        LiveWallpaperTheme::CyberHelmetVisor => Some((HLSL_CYBER_VISOR, false, 6, 1)),
        LiveWallpaperTheme::InteractiveSolarOrrery => Some((HLSL_SOLAR_ORRERY, false, 4, 1)),
        LiveWallpaperTheme::IsometricCozyDesk => Some((HLSL_ISOMETRIC_DESK, false, 6, 1)),
        LiveWallpaperTheme::LiveNightEarthGlobe => Some((HLSL_NIGHT_EARTH_GLOBE, false, 4, 1)),
        _ => None,
    }
}

// ============================================================================
// 15. 16-BIT NOODLE ALLEY (Hand-Dithered 320x180 Pixel Art + Pixel Steam, Neon & Puddle Rain)
// ============================================================================
const HLSL_PIXEL_NEON_ALLEY: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isSynth = (uSimRes.w > 0.5);

    float2 grid = float2(320.0, 180.0);
    float2 pxCoord = floor(uv * grid);
    float2 pixUv = (pxCoord + 0.5) / grid;

    float2 cam = (uExtra.y > 0.5) ? floor((uMouse.xy - 0.5) * float2(6.0, 3.0)) / grid : float2(0.0, 0.0);
    float4 mask0 = tSceneMask.SampleLevel(sClamp, pixUv, 0.0);
    float2 parCoord = floor(clamp(pixUv - cam * (mask0.b - 0.35), float2(0.002, 0.002), float2(0.998, 0.998)) * grid);
    float2 sampleUv = (parCoord + 0.5) / grid;

    // Wet cobblestone horizontal pixel ripple distortion on lower alley street
    float4 mask = tSceneMask.SampleLevel(sClamp, sampleUv, 0.0);
    if (mask.r > 0.5) {
        float wave = floor(sin(parCoord.y * 0.72 + t * 5.2 + sin(parCoord.x * 0.14)) * 1.4);
        sampleUv.x = saturate(sampleUv.x + wave / grid.x);
    }

    float3 col = pow(max(tSceneArt.SampleLevel(sClamp, sampleUv, 0.0).rgb, 0.0), 2.2);
    if (isSynth) {
        col = lerp(col, col * float3(1.18, 0.78, 1.35), 0.52);
    }

    // Soft pixel-quantized neon bloom around signs & ramen shop + subtle flicker
    float flicker = 0.88 + 0.12 * step(0.10, hash12(float2(floor(t * 14.0), 3.1)));
    float3 bloom = (
        pow(max(tSceneArt.SampleLevel(sClamp, saturate(sampleUv + float2( 3.0, 0.0) / grid), 0.0).rgb, 0.0), 2.2) +
        pow(max(tSceneArt.SampleLevel(sClamp, saturate(sampleUv + float2(-3.0, 0.0) / grid), 0.0).rgb, 0.0), 2.2) +
        pow(max(tSceneArt.SampleLevel(sClamp, saturate(sampleUv + float2(0.0,  3.0) / grid), 0.0).rgb, 0.0), 2.2) +
        pow(max(tSceneArt.SampleLevel(sClamp, saturate(sampleUv + float2(0.0, -3.0) / grid), 0.0).rgb, 0.0), 2.2)
    ) * 0.25;
    col += col * mask.g * (0.45 * flicker + uAudio.x * 0.85) + max(bloom - 0.28, 0.0) * 0.42;

    // Distant tiny glowing cyber traffic lights drifting horizontally down back alley gap!
    if (pxCoord.x > 94.0 && pxCoord.x < 212.0 && pxCoord.y >= 114.0 && pxCoord.y <= 122.0) {
        float carX = frac((pxCoord.x - floor(t * 36.0)) / 58.0);
        if (carX < 0.09 && pxCoord.y == 118.0) col = float3(1.0, 0.22, 0.36);
        float carX2 = frac((pxCoord.x + floor(t * 28.0)) / 74.0);
        if (carX2 < 0.08 && pxCoord.y == 121.0) col = float3(0.45, 0.94, 1.0);
    }

    // Rising crisp pixel ramen steam puffs from the 3 bowls on the right-hand stall counter
    if (pxCoord.x >= 224.0 && pxCoord.x <= 306.0 && pxCoord.y >= 64.0 && pxCoord.y <= 108.0) {
        float sy = pxCoord.y + floor(t * 13.0);
        float sx = pxCoord.x + floor(sin(sy * 0.24) * 2.0);
        float st = hash12(floor(float2(sx / 3.0, sy / 3.0)));
        float fade = smoothstep(64.0, 84.0, pxCoord.y) * smoothstep(108.0, 94.0, pxCoord.y);
        if (st > 0.76) col = lerp(col, float3(0.84, 0.84, 0.92), fade * 0.38);
    }

    // 2 layers of crisp 1-pixel diagonal cyber rain streaks
    for (int l = 0; l < 2; l++) {
        float fl = (float)l;
        float speed = 95.0 + fl * 55.0;
        float rx = pxCoord.x + floor(pxCoord.y * 0.25);
        float colSeed = hash12(float2(rx, fl * 17.3));
        if (colSeed > 0.90) {
            float ry = frac((pxCoord.y - t * speed + colSeed * 180.0) / (38.0 - fl * 10.0));
            if (ry < 0.20) col += (isSynth ? float3(0.75, 0.45, 1.0) : float3(0.45, 0.85, 1.0)) * (0.34 + fl * 0.28);
        }
    }

    // Pixelated puddle splash rings on clicks
    for (int r = 0; r < 8; r++) {
        float age = uResTime.z - uRipples[r].z;
        if (age > 0.0 && age < 1.2 && uRipples[r].w > 0.01 && pxCoord.y >= 128.0) {
            float2 rc = floor(uRipples[r].xy * grid);
            float d = length((pxCoord - rc) * float2(1.0, 2.2));
            if (abs(d - floor(age * 42.0)) < 1.3) col += float3(0.96, 0.50, 0.88) * (1.0 - age / 1.2) * 0.70;
        }
    }

    // Subtle crisp 16-bit CRT scanline micro-depth
    float scan = 0.95 + 0.05 * sin(uv.y * 540.0 * PI);
    return float4(finalizeArtColor(col * scan, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 16. FORGED CARBON & TITANIUM (True Forged Chopped-Tow Flakes + 2x2 Twill + CNC Torx Screws!)
// ============================================================================
const HLSL_FORGED_CARBON: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

// True Forged Carbon chopped-tow Voronoi marble flakes with random per-flake anisotropic fiber angle!
void evalForgedFlakes(float2 p, out float3 outN, out float outSheen, out float outSeam) {
    float2 q = p * 16.0;
    float2 n = floor(q);
    float2 f = frac(q);
    float md = 8.0;
    float2 bestId = float2(0.0, 0.0);
    float2 bestR = float2(0.0, 0.0);
    for (int j = -1; j <= 1; j++) {
        for (int i = -1; i <= 1; i++) {
            float2 g = float2((float)i, (float)j);
            float2 o = hash22(n + g);
            float2 r = g + o - f;
            float d = dot(r, r);
            if (d < md) { md = d; bestId = n + g; bestR = r; }
        }
    }
    float ang = hash12(bestId + 4.1) * PI;
    float ca = cos(ang), sa = sin(ang);
    float2 rotP = float2(bestR.x * ca - bestR.y * sa, bestR.x * sa + bestR.y * ca);
    float fibers = sin(rotP.y * 52.0) * 0.25 + sin(rotP.y * 115.0) * 0.10;
    outN = normalize(float3(ca * 0.42 + fibers * sa, sa * 0.42 - fibers * ca, 1.0));
    outSheen = 0.45 + 0.55 * hash12(bestId + 11.7);
    outSeam = smoothstep(0.05, 0.35, 0.85 - md);
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isBronze = (uSimRes.w > 0.5);

    float2 p = (uv - 0.5) * float2(aspect, 1.0);
    float2 m = (uExtra.y > 0.5) ? ((uMouse.xy - 0.5) * float2(aspect, 1.0)) : float2(sin(t * 0.5) * 0.42, cos(t * 0.35) * 0.22);

    // 1. Central Forged Carbon chopped-tow chassis plate vs Outer 2x2 diagonal twill weave panels
    float diag = abs(p.x * 0.74 + p.y * 0.67);
    float isTiRail = 1.0 - smoothstep(0.042, 0.047, abs(diag - 0.35));
    float isForgedZone = 1.0 - smoothstep(0.30, 0.31, diag);
    float bevelEdge = exp(-pow((abs(diag - 0.35) - 0.044) * 260.0, 2.0));

    // 2x2 diagonal twill woven carbon fiber
    float2 wp = float2(p.x + p.y, p.y - p.x) * 34.0;
    float2 cell = floor(wp);
    float2 f = frac(wp);
    bool isHoriz = (fmod(abs(cell.x + cell.y), 4.0) < 2.0);
    float uAx = isHoriz ? f.x : f.y;
    float vAx = isHoriz ? f.y : f.x;
    float arch = sin(uAx * PI);
    float3 N_twill = isHoriz
        ? normalize(float3(arch * 0.20, (vAx - 0.5) * 1.45 + sin(vAx * 42.0) * 0.12, 1.0))
        : normalize(float3((vAx - 0.5) * 1.45 + sin(vAx * 42.0) * 0.12, arch * 0.20, 1.0));
    float twillAO = smoothstep(0.0, 0.14, min(vAx, 1.0 - vAx)) * (0.70 + 0.30 * arch);

    // Forged chopped-tow flakes
    float3 N_forged;
    float flakeSheen, flakeSeam;
    evalForgedFlakes(p, N_forged, flakeSheen, flakeSeam);

    // CNC Brushed Titanium Chassis Rail + Machined Torx Hex Machine Screws along rail!
    float railAlong = p.x * 0.67 - p.y * 0.74;
    float railAcross = diag - 0.35;
    float brush = (hash12(float2(floor(railAlong * 280.0), floor(railAcross * 36.0))) - 0.5) * 0.16;
    float3 N_ti = normalize(float3(brush, railAcross * 7.5, 1.0));

    // Recessed Torx hex fasteners spaced along titanium rail!
    float2 screwCell = float2(frac(railAlong * 3.8 + 0.5) - 0.5, railAcross * 3.8);
    float dScrew = length(screwCell);
    float isScrew = (isTiRail > 0.5) ? (1.0 - smoothstep(0.075, 0.088, dScrew)) : 0.0;
    float screwRing = exp(-pow((dScrew - 0.082) * 140.0, 2.0)) * isTiRail;
    float torxStar = 1.0 - smoothstep(0.032 + 0.010 * cos(atan2(screwCell.y, screwCell.x) * 6.0), 0.044, dScrew);
    if (isScrew > 0.5) {
        N_ti = normalize(float3(screwCell.x * 8.0, screwCell.y * 8.0, 1.0));
    }

    float3 N_carb = lerp(N_twill, N_forged, isForgedZone);
    float aoCarb = lerp(twillAO, 0.58 + 0.42 * flakeSeam, isForgedZone);
    float3 N = normalize(lerp(N_carb, N_ti, isTiRail));

    float3 L = normalize(float3(m - p, 0.32));
    float3 V = float3(0.0, 0.0, 1.0);
    float3 H = normalize(L + V);
    float dm = length(p - m);
    float atten = exp(-dm * dm * 1.45);

    float diff = saturate(dot(N, L));
    float specWide = pow(saturate(dot(N, H)), isTiRail > 0.5 ? 24.0 : 16.0);
    float specSharp = pow(saturate(dot(N, H)), isTiRail > 0.5 ? 96.0 : 68.0);

    float3 carbCol = isBronze ? float3(0.028, 0.022, 0.016) : float3(0.018, 0.022, 0.028);
    float3 tiCol   = isBronze ? float3(0.34, 0.23, 0.14)    : float3(0.24, 0.28, 0.35);
    float3 specCol = isBronze ? float3(1.0, 0.78, 0.46)     : float3(0.84, 0.93, 1.0);
    float3 accent  = isBronze ? float3(1.0, 0.56, 0.18)     : float3(0.20, 0.84, 1.0);

    float3 base = lerp(carbCol * aoCarb * lerp(1.0, flakeSheen, isForgedZone), tiCol * (1.0 - torxStar * 0.85), isTiRail);
    float3 col = base * (0.28 + diff * (0.65 + atten * 1.45))
               + specCol * (specWide * 0.34 + specSharp * (0.78 + uAudio.z * 0.55)) * (0.28 + atten * 1.6) * lerp(aoCarb, 1.25 - torxStar, isTiRail);
    // Hairline precision CNC glowing recessed plasma seam inside titanium bevel!
    col += specCol * (bevelEdge * (0.30 + atten * 0.72) + screwRing * 0.35);
    col += accent * exp(-pow((abs(diag - 0.35) - 0.047) * 420.0, 2.0)) * (0.42 + uAudio.x * 0.75);

    float2 vc = (uv - 0.5) * float2(1.06, 1.08);
    col *= saturate(1.0 - 0.28 * dot(vc, vc));
    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 17. NOIR ROOFTOP SEARCHLIGHT (HD Art Deco Skyline + Storm Clouds + Volumetric Searchlight)
// ============================================================================
const HLSL_NOIR_SEARCHLIGHT: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isCrimson = (uSimRes.w > 0.5);

    float2 baseUv = sceneCoverUv(uv, 0.962);
    float2 artDx = ddx(baseUv);
    float2 artDy = ddy(baseUv);
    float4 m0 = tSceneMask.SampleLevel(sClamp, baseUv, 0.0);
    float fg = sampleSmoothMask(baseUv).r;

    float2 cam = (uExtra.y > 0.5) ? (clamp(uPan.zw - 0.5, -0.5, 0.5) * 0.016) : float2(sin(t * 0.25) * 0.004, 0.0);
    float2 parUv = clamp(baseUv - cam * (fg - 0.35), float2(0.002, 0.002), float2(0.998, 0.998));
    float3 col = pow(max(tSceneArt.SampleGrad(sClamp, parUv, artDx, artDy).rgb, 0.0), 2.2);

    // Brooding animated noir storm clouds drifting across upper sky behind spires!
    float skyMask = m0.g;
    float cl = fbm(uv * float2(aspect * 3.2, 3.2) + float2(t * 0.042, 0.0));
    float cl2 = fbm(uv * float2(aspect * 6.0, 6.0) - float2(t * 0.028, 0.0));
    col += (isCrimson ? float3(0.24, 0.06, 0.08) : float3(0.10, 0.14, 0.22)) * smoothstep(0.35, 0.80, cl) * skyMask * 0.55;

    // Subtle graphic-novel Ben-Day halftone dot screen in midtones
    float2 ht = frac(inp.pos.xy / 5.0) - 0.5;
    float dotScreen = smoothstep(0.34, 0.20, length(ht));
    col = lerp(col, col * (0.86 + 0.22 * dotScreen), 0.32);

    // Twin dramatic Art Deco searchlight beams patrolling brooding clouds smoothly (no mouse glow blob)
    float2 origin1 = float2(0.49, 0.90);
    float2 aim1 = float2(0.50 + sin(t * 0.58) * 0.32, 0.24 + cos(t * 0.37) * 0.06);
    float2 dO = (uv - origin1) * float2(aspect, 1.0);
    float2 dAim = normalize((aim1 - origin1) * float2(aspect, 1.0));
    float along = dot(dO, dAim);
    float perp = abs(dO.x * dAim.y - dO.y * dAim.x);
    float coneW = 0.036 + max(along, 0.0) * 0.21;
    float beam1 = step(0.0, along) * smoothstep(coneW * 1.15, coneW * 0.22, perp) * exp(-along * 0.58);

    // Crisp illuminated spotlight disk projecting onto brooding clouds at cursor!
    float dSpot = length((uv - aim1) * float2(aspect, 1.0));
    float spotDisc = exp(-dSpot * dSpot * 58.0) * (0.65 + 0.45 * cl2);
    float spotRim = exp(-pow((dSpot - 0.115) * 95.0, 2.0)) * 0.45;

    // Distant secondary Art Deco searchlight sweeping slowly on right skyline
    float2 orig2 = float2(0.76, 0.86);
    float2 aim2 = float2(0.72 + cos(t * 0.44) * 0.22, 0.18);
    float2 dO2 = (uv - orig2) * float2(aspect, 1.0);
    float2 dA2 = normalize((aim2 - orig2) * float2(aspect, 1.0));
    float al2 = dot(dO2, dA2);
    float pp2 = abs(dO2.x * dA2.y - dO2.y * dA2.x);
    float beam2 = step(0.0, al2) * smoothstep(0.03 + al2 * 0.14, 0.01, pp2) * exp(-al2 * 0.85) * 0.42;

    float3 beamCol = isCrimson ? float3(1.0, 0.16, 0.22) : float3(0.84, 0.91, 1.0);
    float behindFg = 1.0 - fg * 0.88;
    col += beamCol * (beam1 * (0.24 + cl * 0.28) + beam2 * 0.35 + (spotDisc * 0.42 + spotRim * 0.25) * skyMask) * behindFg * (1.0 + uAudio.x * 0.38);

    // Click thunderbolt lightning flash illuminating entire gothic skyline!
    float flash = 0.0;
    for (int r = 0; r < 8; r++) {
        float age = uResTime.z - uRipples[r].z;
        if (age > 0.0 && age < 0.38 && uRipples[r].w > 0.01) flash += exp(-age * 10.5) * uRipples[r].w;
    }
    col += beamCol * flash * (0.42 + cl * 0.25) * behindFg;

    // Crisp diagonal comic-book noir ink rain streaks
    float2 rp = float2(uv.x * aspect * 30.0 + uv.y * 8.0, uv.y * 8.0 - t * 6.8);
    float2 rid = floor(rp);
    float2 rf = frac(rp);
    if (hash12(rid + 7.4) > 0.80) {
        float streak = smoothstep(0.055, 0.008, abs(rf.x - 0.5)) * smoothstep(0.0, 0.3, rf.y) * smoothstep(0.85, 0.4, rf.y);
        col += lerp(float3(0.75, 0.82, 0.94), beamCol, 0.35) * streak * 0.28;
    }

    return float4(finalizeArtColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 18. CATHEDRAL ROSE WINDOW (3D Carved Gothic Limestone Tracery + Antique Stained Glass + Beams)
// ============================================================================
const HLSL_CATHEDRAL_ROSE: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float roseTraceryDist(float2 p) {
    float r = length(p);
    float ang = atan2(p.y, p.x);
    float seg = 2.0 * PI / 12.0;
    float aMod = abs(frac((ang + PI) / seg) - 0.5) * seg;
    float aHalf = abs(frac((ang + PI) / (seg * 0.5)) - 0.5) * (seg * 0.5);

    // Concentric Gothic stone rib circles
    float dRing = min(min(abs(r - 0.072), abs(r - 0.195)), min(abs(r - 0.335), abs(r - 0.435)));
    // Primary & secondary radial mullions
    float dSpoke = abs(sin(aMod)) * r;
    float dSubSpoke = (r > 0.195 && r < 0.435) ? (abs(sin(aHalf)) * r + 0.003) : 1.0;
    // Pointed Gothic trefoil lancet arches & outer quatrefoil oculi
    float dLancet = abs(length(float2(r - 0.265, aMod * 0.26)) - 0.068);
    float dOuterFoil = abs(length(float2(r - 0.386, aHalf * 0.38)) - 0.036);
    float dInnerFoil = abs(length(float2(r - 0.134, aMod * 0.13)) - 0.036);
    return min(min(dRing, min(dSpoke, dSubSpoke)), min(dLancet, min(dOuterFoil, dInnerFoil)));
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isSapphire = (uSimRes.w > 0.5);

    float2 p = (uv - 0.5) * float2(aspect, 1.0);
    float r = length(p);
    float ang = atan2(p.y, p.x);
    float seg = 2.0 * PI / 12.0;
    float segIdx = floor((ang + PI) / seg);
    float aMod = abs(frac((ang + PI) / seg) - 0.5) * seg;

    // 3D beveled carved Gothic limestone tracery & oxidized lead cames!
    float dT = roseTraceryDist(p);
    float isLead = 1.0 - smoothstep(0.0045, 0.0095, dT);
    float isStoneFrame = smoothstep(0.440, 0.456, r);
    // Real finite-difference 3D carved bevel normal on the stone tracery & recessed nave wall!
    float e = 0.002;
    float hT = saturate(1.0 - dT * 65.0) + smoothstep(0.435, 0.475, r);
    float hTR = saturate(1.0 - roseTraceryDist(p + float2(e, 0.0)) * 65.0) + smoothstep(0.435, 0.475, length(p + float2(e, 0.0)));
    float hTU = saturate(1.0 - roseTraceryDist(p + float2(0.0, e)) * 65.0) + smoothstep(0.435, 0.475, length(p + float2(0.0, e)));
    float3 N_stone = normalize(float3((hT - hTR) * 14.0, (hT - hTU) * 14.0, 1.0));

    // Deep cathedral antique stained glass palette (rich saturated jewel tones — NOT pastel!)
    float3 cRuby = isSapphire ? float3(0.06, 0.26, 0.92) : float3(0.82, 0.05, 0.14);
    float3 cGold = isSapphire ? float3(0.08, 0.72, 0.64) : float3(0.95, 0.58, 0.08);
    float3 cBlue = isSapphire ? float3(0.32, 0.12, 0.82) : float3(0.06, 0.20, 0.84);
    float3 cEmer = isSapphire ? float3(0.55, 0.82, 1.0)  : float3(0.06, 0.56, 0.30);

    float dLan = abs(length(float2(r - 0.265, aMod * 0.26)) - 0.068);
    float3 glassCol = cGold;
    if (r < 0.072) {
        glassCol = lerp(cGold * 1.2, cRuby, smoothstep(0.015, 0.072, r));
    } else if (r < 0.195) {
        glassCol = (fmod(segIdx, 2.0) < 0.5) ? cRuby : cBlue;
    } else if (r < 0.335) {
        glassCol = (dLan < 0.024) ? cGold : ((fmod(segIdx, 3.0) < 1.0) ? cRuby : ((fmod(segIdx, 3.0) < 2.0) ? cBlue : cEmer));
    } else {
        glassCol = (fmod(segIdx, 2.0) < 0.5) ? cGold : cBlue;
    }

    // Handmade antique mouth-blown cathedral glass ripples, kiln-fired grisaille shading & micro lead rings!
    float glassRipple = 0.62 + 0.52 * fbm(p * 32.0 + float2(segIdx * 1.7, 0.0));
    float grisaille = 0.78 + 0.22 * sin(r * 95.0) * cos(ang * 24.0);
    float leadShadow = smoothstep(0.008, 0.026, dT); // dark lead solder edge shadow inside each pane!
    glassCol *= glassRipple * grisaille * (0.48 + 0.52 * leadShadow);

    // Cursor-steered external cathedral sunlight angle casting real volumetric colored god-rays!
    float2 sunDir = (uExtra.y > 0.5) ? ((uMouse.xy - 0.5) * float2(aspect, 1.0)) : float2(sin(t * 0.28) * 0.36, -0.18);
    float dSun = length(p - sunDir * 0.55);
    float sunLit = 0.42 + 1.55 * exp(-dSun * dSun * 3.4) + uAudio.x * 0.38;

    // Carved dark Gothic cathedral ashlar masonry blocks framing the rose window
    float2 stoneBrick = float2(p.x * 12.0 + floor(p.y * 24.0) * 0.5, p.y * 24.0);
    float mortar = smoothstep(0.04, 0.10, min(frac(stoneBrick.x), frac(stoneBrick.y)));
    float3 L_st = normalize(float3(sunDir - p, 0.45));
    float stDiff = 0.25 + 0.75 * saturate(dot(N_stone, L_st));
    float3 stoneWall = float3(0.016, 0.015, 0.020) * (0.65 + 0.45 * fbm(p * 24.0)) * (0.55 + 0.45 * mortar) * stDiff;
    // Colored stained-glass light bouncing gently onto the carved stone mullions & surrounding arch!
    stoneWall += lerp(cRuby, cGold, 0.5) * exp(-max(r - 0.44, 0.0) * 14.0) * 0.08 * sunLit;

    float3 col = lerp(glassCol * sunLit, stoneWall, saturate(isLead + isStoneFrame));

    // Volumetric stained-glass colored sunbeams streaming through dusty cathedral air
    float2 rayP = p - sunDir * 0.38;
    float rayA = atan2(rayP.y, rayP.x);
    float beams = pow(0.5 + 0.5 * cos(rayA * 12.0 + t * 0.14), 3.2) * exp(-length(rayP) * 1.45);
    float3 beamHue = lerp(lerp(cRuby, cGold, 0.5 + 0.5 * sin(rayA * 6.0)), cBlue, 0.35 + 0.35 * cos(rayA * 4.0));
    col += beamHue * beams * 0.28 * (1.0 - isLead * 0.45);

    // Floating sunlit incense dust motes drifting slowly through the stained-glass beams
    float2 mp = p * 14.0 + float2(t * 0.04, -t * 0.07);
    float2 mid = floor(mp);
    float mh = hash12(mid + 5.9);
    if (mh > 0.78) {
        float d = length(frac(mp) - 0.5 - (hash22(mid + 1.4) - 0.5) * 0.6);
        col += beamHue * exp(-d * d * 260.0) * (0.4 + 0.6 * sin(t * 2.2 + mh * 20.0)) * 0.38;
    }

    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 19. FLOATING SKY ISLANDS (Stratified Craggy Cliffs + Pine Shrine + Airships + Waterfalls)
// ============================================================================
const HLSL_FLOATING_ISLANDS: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float4 evalIslandHD(float2 p, float2 c, float sc, float t, bool isSunset, bool isHero) {
    float2 q = (p - c) / sc;
    if (abs(q.x) > 1.55 || q.y < -0.95 || q.y > 2.5) return float4(0.0, 0.0, 0.0, 0.0);

    float grassTop = -0.14 - 0.11 * cos(q.x * 2.7) - 0.04 * sin(q.x * 7.8);
    float rockBot = 0.78 * pow(saturate(1.0 - abs(q.x) * 0.86), 1.32) + 0.16 * sin(q.x * 11.5) + 0.07 * cos(q.x * 23.0);

    float3 col = float3(0.0, 0.0, 0.0);
    float alpha = 0.0;

    // Tiny silhouetted Ghibli hilltop pine trees & glowing lantern shrine on hero island crown!
    if (isHero && q.y < grassTop + 0.04 && q.y > grassTop - 0.42 && abs(q.x) < 0.78) {
        // Stylized gnarled windswept hilltop tree on left crown
        float2 tr = q - float2(-0.34, grassTop - 0.02);
        float trunk = smoothstep(0.035, 0.012, abs(tr.x + tr.y * 0.18)) * step(-0.26, tr.y) * step(tr.y, 0.04);
        float crown = smoothstep(0.24, 0.16, length(float2((tr.x + 0.05) * 0.85, (tr.y + 0.25) * 1.45)));
        // Tiny hilltop stone Torii gate on right crown
        float2 tg = q - float2(0.32, grassTop + 0.01);
        float pillars = (smoothstep(0.016, 0.006, abs(tg.x - 0.07)) + smoothstep(0.016, 0.006, abs(tg.x + 0.07))) * step(-0.18, tg.y) * step(tg.y, 0.03);
        float lintel = smoothstep(0.018, 0.006, abs(tg.y + 0.16)) * step(abs(tg.x), 0.13);
        float shrineM = saturate(pillars + lintel);
        float treeM = saturate(trunk + crown);
        if (treeM > 0.05) {
            col = isSunset ? float3(0.14, 0.20, 0.14) : float3(0.06, 0.26, 0.16);
            alpha = treeM;
        }
        if (shrineM > 0.05) {
            col = float3(0.68, 0.16, 0.14);
            alpha = max(alpha, shrineM);
        }
    }

    // Sculpted Stratified Rock Cliff Underside + Lush Rolling Emerald Meadow Cap + Hanging Vines!
    if (q.y >= grassTop && q.y <= rockBot && abs(q.x) < 1.14) {
        float edge = smoothstep(1.14, 1.05, abs(q.x)) * smoothstep(rockBot, rockBot - 0.04, q.y) * smoothstep(grassTop - 0.02, grassTop + 0.03, q.y);
        float strata = 0.72 + 0.28 * sin(q.y * 32.0 + fbm(q * 7.5) * 5.5);
        float crag = fbm(q * 8.5);
        float sunSide = saturate(-q.x * 0.58 + 0.52);
        float isGrass = 1.0 - smoothstep(grassTop + 0.06, grassTop + 0.16, q.y + crag * 0.08);
        float3 rockShad = isSunset ? float3(0.18, 0.12, 0.18) : float3(0.14, 0.17, 0.24);
        float3 rockLit  = isSunset ? float3(0.68, 0.38, 0.28) : float3(0.50, 0.45, 0.38);
        float3 rock = lerp(rockShad, rockLit, sunSide * (0.45 + 0.55 * crag)) * strata;
        float3 grass = isSunset ? lerp(float3(0.18, 0.32, 0.15), float3(0.72, 0.60, 0.22), sunSide)
                                : lerp(float3(0.08, 0.36, 0.20), float3(0.38, 0.78, 0.34), sunSide);
        col = lerp(rock, grass, isGrass);
        alpha = max(alpha, edge);
    }

    // Tapering Glittering Silver-Turquoise Waterfall dissolving softly into mist right below the cliff!
    if (q.y > grassTop + 0.12 && q.y < 1.55 && abs(q.x - 0.14) < 0.14) {
        float drop = saturate((q.y - (grassTop + 0.12)) / 1.35);
        float wTap = lerp(0.058, 0.016, drop);
        float sway = sin(q.y * 6.5 - t * 2.5) * 0.014 * drop;
        float wx = 1.0 - smoothstep(wTap * 0.42, wTap, abs(q.x - 0.14 - sway));
        float fade = smoothstep(1.48, 0.45, q.y) * smoothstep(grassTop + 0.10, grassTop + 0.24, q.y);
        float foam = 0.62 + 0.38 * sin(q.y * 38.0 - t * 9.5 + q.x * 24.0);
        float wf = wx * fade * foam;
        float3 wfCol = isSunset ? float3(1.0, 0.90, 0.78) : float3(0.76, 0.96, 1.0);
        col = lerp(col, wfCol, saturate(wf));
        alpha = max(alpha, saturate(wf * 0.90));
    }
    return float4(col, alpha);
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isSunset = (uSimRes.w > 0.5);

    float2 p = uv * float2(aspect, 1.0);
    float2 cam = (uExtra.y > 0.5) ? ((uMouse.xy - 0.5) * 0.085) : float2(sin(t * 0.2) * 0.02, 0.0);

    // Rich azure Ghibli sky with vivid cerulean depth & sunlit horizon warmth!
    float3 skyTop = isSunset ? float3(0.09, 0.09, 0.30) : float3(0.035, 0.20, 0.62);
    float3 skyMid = isSunset ? float3(0.62, 0.28, 0.36) : float3(0.14, 0.48, 0.86);
    float3 skyBot = isSunset ? float3(1.0, 0.64, 0.34)  : float3(0.58, 0.82, 0.96);
    float3 col = lerp(skyTop, skyMid, smoothstep(0.0, 0.55, uv.y));
    col = lerp(col, skyBot, smoothstep(0.52, 1.0, uv.y));

    // Sculpted 3D sunlit cumulus cloud banks floating cleanly in lower horizon & far sky (zero flat white washout!)
    float2 cp = float2(p.x * 1.9 - t * 0.020, p.y * 2.8);
    float cl = fbm(cp) + 0.45 * fbm(cp * 2.3 + float2(2.4, 1.1));
    float clLit = fbm(cp - float2(0.05, 0.08));
    float puffMask = smoothstep(0.58, 0.86, cl) * smoothstep(0.15, 0.65, uv.y);
    float lowSea = smoothstep(0.74, 0.96, uv.y + (cl - 0.5) * 0.24);
    float cloudMask = saturate(max(puffMask * 0.72, lowSea));
    float3 clDark = isSunset ? float3(0.46, 0.26, 0.38) : float3(0.32, 0.50, 0.74);
    float3 clBright = isSunset ? float3(1.0, 0.88, 0.72) : float3(0.98, 0.99, 1.0);
    col = lerp(col, lerp(clDark, clBright, saturate((cl - clLit) * 4.5 + 0.58)), cloudMask * 0.86);

    // 2 tiny detailed Brass & Canvas Sky Airships cruising peacefully between the islands!
    for (int ai = 0; ai < 2; ai++) {
        float fa = (float)ai;
        float ax = frac(0.18 + fa * 0.48 + t * (0.015 + fa * 0.008)) * aspect;
        float ay = 0.25 + fa * 0.14 + sin(t * 0.8 + fa * 2.0) * 0.01;
        float2 aq = (p - float2(ax, ay) + cam * (0.3 + fa * 0.2)) / (0.042 - fa * 0.012);
        float hull = 1.0 - smoothstep(0.92, 1.0, length(float2(aq.x * 0.55, aq.y * 1.65)));
        float gond = step(abs(aq.x), 0.45) * step(0.58, aq.y) * step(aq.y, 0.92);
        if (hull > 0.05) col = lerp(col, float3(0.92, 0.86, 0.74) * (0.7 + 0.35 * saturate(-aq.y)), hull);
        if (gond > 0.5) col = float3(0.32, 0.20, 0.14);
    }

    // 3 multi-depth floating sky islands (hero island includes hilltop tree & crimson Torii shrine!)
    float4 isl1 = evalIslandHD(p, float2(0.22 * aspect, 0.44 + sin(t * 0.72) * 0.015) - cam * 0.35, 0.145, t, isSunset, false);
    float4 isl2 = evalIslandHD(p, float2(0.80 * aspect, 0.38 + sin(t * 0.64 + 1.8) * 0.018) - cam * 0.52, 0.175, t, isSunset, false);
    float4 isl3 = evalIslandHD(p, float2(0.50 * aspect, 0.56 + sin(t * 0.58 + 3.4) * 0.014) - cam * 0.88, 0.255, t, isSunset, true);

    col = lerp(col, isl1.rgb, isl1.a);
    col = lerp(col, isl2.rgb, isl2.a);
    col = lerp(col, isl3.rgb, isl3.a);

    // Drifting sunlit dandelion seeds
    float2 sp = p * 9.5 - float2(t * 0.42, -sin(t * 0.6) * 0.18);
    float2 sid = floor(sp);
    if (hash12(sid + 13.7) > 0.78) {
        float d = length(frac(sp) - 0.5 - (hash22(sid + 2.1) - 0.5) * 0.55);
        col += float3(1.0, 0.98, 0.88) * exp(-d * d * 280.0) * 0.78;
    }

    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 20. MATTE CLAY LAVA LAMP (Blender Cycles 3D Multi-Color Clay Metaballs + Floor Shadows & AO!)
// ============================================================================
const HLSL_CLAY_LAVA_LAMP: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

// Smooth polynomial smin returning (dist, blend_weight) so clay colors blend seamlessly across bridges!
float2 sminBlend(float a, float b, float k) {
    float h = saturate(0.5 + 0.5 * (b - a) / k);
    return float2(lerp(b, a, h) - k * h * (1.0 - h), h);
}

float4 mapClayScene(float3 p, float t, float2 mPos, float mAct, float audioBump, bool isSage) {
    float3 pal[6];
    if (isSage) {
        pal[0] = float3(0.32, 0.64, 0.50); pal[1] = float3(0.62, 0.52, 0.82); pal[2] = float3(0.92, 0.84, 0.68);
        pal[3] = float3(0.24, 0.48, 0.64); pal[4] = float3(0.84, 0.60, 0.56); pal[5] = float3(0.42, 0.74, 0.62);
    } else {
        pal[0] = float3(0.94, 0.36, 0.32); pal[1] = float3(0.98, 0.66, 0.38); pal[2] = float3(0.94, 0.82, 0.72);
        pal[3] = float3(0.76, 0.36, 0.54); pal[4] = float3(0.38, 0.62, 0.60); pal[5] = float3(0.96, 0.52, 0.44);
    }
    float d = 10.0;
    float3 col = pal[0];
    for (int i = 0; i < 6; i++) {
        float fi = (float)i;
        float x = sin(t * (0.40 + fi * 0.065) + fi * 2.15) * (0.72 + 0.20 * cos(fi * 3.1));
        float y = sin(t * (0.34 + fi * 0.085) + fi * 1.42) * 0.42 + 0.06;
        float z = cos(t * (0.29 + fi * 0.058) + fi * 1.90) * 0.28;
        float r = (0.21 + 0.065 * sin(fi * 2.7 + t * 0.75)) * (1.0 + audioBump * 0.14);
        float di = length(p - float3(x, y, z)) - r;
        float2 sb = sminBlend(d, di, 0.28);
        d = sb.x;
        col = lerp(pal[i], col, sb.y);
    }
    // Interactive cursor polymer-clay sphere merging smoothly with the cluster!
    float3 mp = float3(mPos.x * 1.25, -mPos.y * 0.78 + 0.05, 0.14);
    float dm = length(p - mp) - (0.17 * mAct + 0.02);
    float2 sm = sminBlend(d, dm, 0.26);
    d = sm.x;
    col = lerp(isSage ? float3(0.94, 0.88, 0.74) : float3(0.98, 0.78, 0.44), col, sm.y);
    return float4(col, d);
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isSage = (uSimRes.w > 0.5);

    float2 p = (uv - 0.5) * float2(aspect, 1.0);
    float2 m = (uMouse.xy - 0.5) * float2(aspect, 1.0);
    float mAct = uMouseVel.z * uExtra.y;
    float audioBump = uAudio.x + uMouseVel.w * 0.5;

    // Warm tactile architectural cyclorama studio backdrop + studio pedestal floor!
    float3 ro = float3(p.x * 1.72, -p.y * 1.72 + 0.05, 2.35);
    float3 rd = normalize(float3(p.x * 0.16, -p.y * 0.16 - 0.04, -1.0));

    float3 bgTop = isSage ? float3(0.068, 0.095, 0.092) : float3(0.115, 0.082, 0.092);
    float3 bgBot = isSage ? float3(0.032, 0.045, 0.048) : float3(0.052, 0.038, 0.046);
    float3 col = lerp(bgTop, bgBot, uv.y);

    // Ray-march floor plane (`y = -0.68`) & clay metaballs together!
    float tFloor = (-0.68 - ro.y) / min(rd.y, -0.0001);
    float dist = 0.0;
    bool hitClay = false;
    float3 clayAlb = float3(0.8, 0.6, 0.5);
    for (int st = 0; st < 48; st++) {
        float3 pos = ro + rd * dist;
        float4 res = mapClayScene(pos, t, m, mAct, audioBump, isSage);
        if (res.w < 0.0022) {
            hitClay = true;
            clayAlb = res.rgb;
            break;
        }
        dist += res.w;
        if (dist > 4.6) break;
    }

    if (hitClay) {
        float3 pos = ro + rd * dist;
        float e = 0.0035;
        float3 N = normalize(float3(
            mapClayScene(pos + float3(e, 0, 0), t, m, mAct, audioBump, isSage).w - mapClayScene(pos - float3(e, 0, 0), t, m, mAct, audioBump, isSage).w,
            mapClayScene(pos + float3(0, e, 0), t, m, mAct, audioBump, isSage).w - mapClayScene(pos - float3(0, e, 0), t, m, mAct, audioBump, isSage).w,
            mapClayScene(pos + float3(0, 0, e), t, m, mAct, audioBump, isSage).w - mapClayScene(pos - float3(0, 0, e), t, m, mAct, audioBump, isSage).w
        ));
        // Subtle tactile ceramic / polymer-clay micro-bump texture!
        float grain = (fbm(pos.xy * 26.0 + pos.z * 8.0) - 0.5) * 0.08;
        N = normalize(N + float3(grain, -grain * 0.8, 0.0));

        float3 L1 = normalize(float3(-0.48, 0.74, 0.48));
        float3 L2 = normalize(float3(0.68, -0.32, 0.42));
        float diff1 = saturate(dot(N, L1));
        float diff2 = saturate(dot(N, L2));
        float wrapSSS = saturate((dot(N, L1) + 0.55) / 1.55);
        float rim = pow(1.0 - saturate(dot(N, -rd)), 2.5);
        float softSpec = pow(saturate(dot(N, normalize(L1 - rd))), 18.0);
        // 3-step SDF Ambient Occlusion in clay crevices where blobs merge!
        float ao = saturate(0.45 + mapClayScene(pos + N * 0.14, t, m, mAct, audioBump, isSage).w * 4.2);

        col = clayAlb * ao * (0.24 + diff1 * 0.72 + wrapSSS * 0.24 + diff2 * 0.26)
            + lerp(clayAlb, float3(1.0, 0.96, 0.90), 0.55) * (rim * 0.38 + softSpec * 0.26) * ao;
    } else if (rd.y < -0.005 && tFloor > 0.0 && tFloor < 14.0) {
        // Curved studio cyclorama floor catching REAL soft ray-marched shadow under floating clay blobs!
        float3 fpos = ro + rd * tFloor;
        float shDist = mapClayScene(float3(fpos.x, -0.22, fpos.z), t, m, mAct, audioBump, isSage).w;
        float shadow = smoothstep(-0.18, 0.52, shDist);
        float floorFade = exp(-dot(fpos.xz, fpos.xz) * 0.24);
        float3 floorCol = lerp(bgBot, isSage ? float3(0.085, 0.115, 0.112) : float3(0.14, 0.105, 0.112), floorFade);
        col = lerp(col, floorCol * (0.42 + 0.58 * shadow), smoothstep(12.0, 2.5, tFloor));
    }

    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 21. CAMPFIRE WOODS & MIST (Feathery Pine Conifers + Moonlit Fog + Roaring Campfire Flames!)
// ============================================================================
const HLSL_CAMPFIRE_WOODS: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

// Organic feathery Pacific Northwest pine silhouette with irregular tree heights & branch tiers!
float pineForestH(float x, float freq, float baseH, float seed) {
    float hill = sin(x * freq + seed) * 0.042 + cos(x * freq * 2.3 - seed) * 0.025 + (fbm(float2(x * 1.4, seed)) - 0.5) * 0.04;
    float px = x * freq * 9.5 + sin(x * 3.7 + seed) * 0.45 + seed;
    float tCell = floor(px);
    float tf = abs(frac(px) - 0.5) * 2.0;
    float hRand = hash12(float2(tCell, seed));
    float th = (0.025 + hRand * hRand * 0.095);
    float bough = 0.84 + 0.16 * sin(tf * 30.0 + tCell * 3.1);
    return baseH + hill - pow(saturate(1.0 - tf), 1.45) * th * bough;
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isHearth = (uSimRes.w > 0.5);

    float2 p = uv * float2(aspect, 1.0);
    float2 cam = (uExtra.y > 0.5) ? ((uMouse.xy - 0.5) * 0.048) : float2(sin(t * 0.2) * 0.01, 0.0);

    // Crisp alpine twilight starry sky + faint crescent moon!
    float3 skyTop = isHearth ? float3(0.024, 0.020, 0.052) : float3(0.010, 0.024, 0.062);
    float3 skyBot = isHearth ? float3(0.16, 0.080, 0.062)  : float3(0.062, 0.125, 0.215);
    float3 col = lerp(skyTop, skyBot, pow(uv.y, 0.78));

    if (uv.y < 0.52) {
        float2 sq = p * 26.0;
        float sh = hash12(floor(sq) + 4.9);
        if (sh > 0.82) {
            float d = length(frac(sq) - 0.5 - (hash22(floor(sq) + 1.3) - 0.5) * 0.6);
            col += float3(0.86, 0.92, 1.0) * exp(-d * d * 540.0) * (1.0 - uv.y / 0.52) * 0.55;
        }
        float2 moonP = float2(0.32 * aspect, 0.16) - cam * 0.12;
        float dM = length(p - moonP);
        float dCut = length(p - (moonP + float2(0.014, -0.008)));
        col += float3(0.88, 0.94, 1.0) * (smoothstep(0.036, 0.030, dM) * smoothstep(0.028, 0.035, dCut) + exp(-dM * dM * 65.0) * 0.28);
    }

    // Shifting volumetric moonlight shafts slicing diagonally through the misty woods
    float rayX = (uv.x - 0.32) * aspect - uv.y * 0.34 - cam.x * 0.55;
    float godRays = pow(0.5 + 0.5 * sin(rayX * 11.0 + t * 0.16), 2.6) * smoothstep(0.84, 0.0, uv.y);
    col += (isHearth ? float3(0.42, 0.28, 0.24) : float3(0.16, 0.36, 0.62)) * godRays * 0.24;

    // 5 multi-depth feathery pine forest ridges separated by backlit drifting valley mist!
    float3 mistCol = isHearth ? float3(0.26, 0.14, 0.10) : float3(0.09, 0.17, 0.26);
    float layers[5] = { 0.44, 0.53, 0.63, 0.74, 0.85 };
    for (int li = 0; li < 5; li++) {
        float fl = (float)li;
        float par = 0.16 + fl * 0.24;
        float rY = pineForestH(p.x - cam.x * par, 1.2 + fl * 0.36, layers[li] - cam.y * par * 0.35, fl * 4.7 + 1.1);
        if (uv.y > rY) {
            float3 treeCol = lerp(float3(0.032, 0.056, 0.088), float3(0.006, 0.008, 0.012), fl / 4.0);
            // Warm campfire bounce light illuminating the closest pine ridge silhouettes!
            float fireBounce = (li >= 3) ? exp(-pow((uv.x - 0.5) * 3.2, 2.0)) * 0.24 : 0.0;
            treeCol += float3(0.95, 0.42, 0.12) * fireBounce * smoothstep(rY + 0.04, rY, uv.y);
            col = lerp(col, treeCol, smoothstep(rY, rY + 0.010, uv.y));
        }
        float mistBand = exp(-pow((uv.y - layers[li]) * 14.0, 2.0)) * fbm(float2(p.x * 2.6 - t * (0.038 + fl * 0.014), fl * 3.0));
        col += mistCol * mistBand * 0.24;
    }

    // Roaring Animated Campfire Flames & Natural Stone-Ring Ember Bed at Bottom Center!
    float2 fireC = float2(0.50 * aspect, 0.975) - cam * 0.95;
    float2 fp = p - fireC;
    float flicker = 0.86 + 0.14 * sin(t * 8.2) * cos(t * 4.7) + uAudio.x * 0.55;
    col += float3(1.0, 0.36, 0.07) * exp(-dot(fp * float2(0.95, 1.55), fp * float2(0.95, 1.55)) * 12.0) * 0.52 * flicker;
    // Dark foreground hearth mound & glowing ember bed framing bottom of campfire
    float mound = smoothstep(0.052, 0.012, length(float2(fp.x * 0.52, fp.y - 0.018)));
    col = lerp(col, float3(0.010, 0.006, 0.005), mound * 0.92);
    col += float3(1.0, 0.42, 0.08) * exp(-dot(fp * float2(1.8, 4.5), fp * float2(1.8, 4.5)) * 18.0) * 0.65 * flicker;
    // Sculpted flickering flame tongues dancing upward
    if (fp.y < 0.015 && fp.y > -0.22 && abs(fp.x) < 0.13) {
        float fy = saturate(-fp.y / 0.20);
        float sway = sin(fy * 8.0 - t * 9.5 + fbm(fp * 14.0) * 3.0) * (0.014 + fy * 0.032);
        float fW = 0.048 * (1.0 - fy * 0.86);
        float fNoise = fbm(float2(fp.x * 22.0, fp.y * 16.0 + t * 4.8));
        float flame = smoothstep(fW, fW * 0.15, abs(fp.x - sway) + (fNoise - 0.5) * 0.028) * (1.0 - fy);
        float3 flCol = lerp(float3(1.0, 0.32, 0.05), float3(1.0, 0.92, 0.55), saturate(flame * 1.4 - fy * 0.5));
        col += flCol * flame * 1.35 * flicker;
    }

    // 36 crisp pinpoint rising golden campfire embers parting & swirling around cursor swipes!
    float2 m = uMouse.xy * float2(aspect, 1.0);
    for (int ei = 0; ei < 36; ei++) {
        float fid = (float)ei;
        float phase = frac(hash12(float2(fid, 2.3)) + t * (0.14 + frac(fid * 0.17) * 0.13));
        float ex = (0.50 + (hash12(float2(fid, 8.1)) - 0.5) * (0.28 + phase * 0.72) + sin(t * 1.9 + fid * 2.7) * 0.045) * aspect;
        float ey = 1.00 - phase * 1.04;
        float2 ep = float2(ex, ey);
        float2 away = ep - m;
        float dM = length(away);
        ep += (away / max(dM, 0.04)) * exp(-dM * dM * 18.0) * 0.13 * uMouseVel.z * uExtra.y;
        float d = length((p - ep) * float2(1.0, 0.58));
        float spark = exp(-d * d * 36000.0) * 1.4 + exp(-d * d * 4800.0) * 0.24;
        col += lerp(float3(1.0, 0.92, 0.52), float3(1.0, 0.30, 0.06), phase) * spark * (1.0 - phase * 0.72) * (1.1 + uAudio.z * 0.55);
    }

    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 22. MIDNIGHT KONBINI WINDOW (Bespoke Lo-Fi Anime Storefront + Transparent Glass Rain + Trails)
// ============================================================================
const HLSL_MIDNIGHT_KONBINI: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float dt = uResTime.w;
    if (uExtra.x < 1.5) return float4(0.36, 0.0, 0.0, 0.0);
    float4 cur = tSimA.Sample(sClamp, uv);
    float fog = saturate(cur.r + dt * 0.024);
    if (uExtra.y > 0.5 && uMouseVel.z > 0.12) {
        float d = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        fog = max(fog - exp(-d * d * 185.0) * (0.26 + dt * 11.0), 0.0);
    }
    for (int r = 0; r < 8; r++) {
        float age = uResTime.z - uRipples[r].z;
        if (age > 0.0 && age < 0.22 && uRipples[r].w > 0.01) {
            float d = length((uv - uRipples[r].xy) * float2(aspect, 1.0));
            fog = max(fog - exp(-d * d * 95.0) * 0.65, 0.0);
        }
    }
    return float4(fog, 0.0, 0.0, 0.0);
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isWarm = (uSimRes.w > 0.5);

    float fog = tSimA.Sample(sClamp, uv).r;
    float2 baseUv = sceneCoverUv(uv, 0.978);
    float2 artDx = ddx(baseUv);
    float2 artDy = ddy(baseUv);
    float depthB = sampleSmoothMask(baseUv).b;
    float2 cam = (uExtra.y > 0.5) ? (clamp(uPan.zw - 0.5, -0.5, 0.5) * 0.014) : float2(sin(t * 0.22) * 0.004, 0.0);
    float2 parUv = baseUv - cam * (depthB - 0.35);

    // Optical transparent refracting glass raindrops + thin glistening clear water trail above each drop!
    float2 dropDisp = float2(0.0, 0.0);
    float dropClear = 0.0;
    float dropSpec = 0.0;
    float dropRim = 0.0;
    for (int dl = 0; dl < 2; dl++) {
        float fl = (float)dl;
        float2 g = uv * float2(aspect * (14.0 + fl * 9.0), 8.0 + fl * 5.0);
        float colH = hash12(float2(floor(g.x), fl * 19.3));
        g.y -= t * (0.26 + colH * 0.30) + colH * 12.0;
        float2 cid = floor(g);
        float2 f = frac(g) - 0.5;
        float h = hash12(cid + fl * 5.7);
        if (h > 0.65) {
            float wx = sin(g.y * 2.2 + h * 12.0) * 0.14;
            float2 dp = f - float2(wx, 0.0);
            // Thin cleared trail above sliding bead
            float tr = smoothstep(0.045, 0.01, abs(dp.x)) * step(dp.y, 0.0) * smoothstep(-0.5, -0.05, dp.y);
            dropClear = max(dropClear, tr * 0.72);
            float2 sc = dp * float2(1.25, 0.84);
            float d = length(sc);
            float rad = 0.14;
            if (d < rad) {
                float rNorm = d / rad;
                float mD = smoothstep(1.0, 0.70, rNorm);
                float2 n2 = sc / rad;
                float3 n3 = normalize(float3(n2 * 1.4, sqrt(max(0.05, 1.0 - dot(n2, n2)))));
                dropDisp += -n2 * mD * 0.028;
                dropClear = max(dropClear, mD);
                dropSpec = max(dropSpec, pow(saturate(dot(n3, normalize(float3(-0.35, -0.55, 0.75)))), 44.0) * mD);
                dropRim = max(dropRim, smoothstep(0.68, 0.96, rNorm) * mD);
            }
        }
    }

    float4 mask = tSceneMask.SampleLevel(sClamp, saturate(parUv), 0.0);
    float roadRip = sin(parUv.y * 170.0 - t * 3.4 + sin(parUv.x * 28.0) * 1.3) * 0.0022 * mask.r;
    float2 sampleUv = clamp(parUv + dropDisp + float2(roadRip, 0.0), float2(0.003, 0.003), float2(0.997, 0.997));
    float3 sharp = pow(max(tSceneArt.SampleGrad(sClamp, sampleUv, artDx, artDy).rgb, 0.0), 2.2);

    // Subtle exterior falling anime street rain streaks outside window
    float2 extR = float2(uv.x * aspect * 42.0 + uv.y * 5.0, uv.y * 10.0 - t * 7.5);
    float extH = hash12(floor(extR) + 12.1);
    if (extH > 0.86) {
        float st = smoothstep(0.04, 0.005, abs(frac(extR.x) - 0.5)) * smoothstep(0.0, 0.25, frac(extR.y)) * smoothstep(0.75, 0.35, frac(extR.y));
        sharp += float3(0.45, 0.62, 0.88) * st * 0.14 * (1.0 - mask.r * 0.7);
    }

    float blurR = fog * 0.0052 * (1.0 - dropClear * 0.95);
    float3 blurred = sharp;
    if (blurR > 0.0005) {
        blurred = (
            pow(max(tSceneArt.SampleGrad(sClamp, saturate(sampleUv + float2( blurR,  blurR)), artDx, artDy).rgb, 0.0), 2.2) +
            pow(max(tSceneArt.SampleGrad(sClamp, saturate(sampleUv + float2(-blurR,  blurR)), artDx, artDy).rgb, 0.0), 2.2) +
            pow(max(tSceneArt.SampleGrad(sClamp, saturate(sampleUv + float2( blurR, -blurR)), artDx, artDy).rgb, 0.0), 2.2) +
            pow(max(tSceneArt.SampleGrad(sClamp, saturate(sampleUv + float2(-blurR, -blurR)), artDx, artDy).rgb, 0.0), 2.2)
        ) * 0.25;
    }
    float3 col = lerp(sharp, blurred * 0.94 + float3(0.026, 0.038, 0.056) * 0.25, fog * 0.44 * (1.0 - dropClear * 0.95));
    if (isWarm) col *= float3(1.12, 1.02, 0.86);

    col *= (1.0 - dropRim * 0.16);
    col += float3(1.0, 0.84, 0.56) * mask.g * (0.14 + uAudio.x * 0.30);
    col += float3(0.90, 0.95, 1.0) * dropSpec * (0.60 + uAudio.z * 0.35);

    return float4(finalizeArtColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 23. SUBMARINE PORTHOLE TRENCH (Weathered Naval Brass + Dog-Clamps + Fish School + Manta Rays)
// ============================================================================
const HLSL_SUBMARINE_PORTHOLE: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float evalMantaHD(float2 p, float2 c, float sc, float t, float phase) {
    float2 q = (p - c) / sc;
    if (abs(q.x) > 1.8 || abs(q.y) > 0.9) return 0.0;
    float flap = sin(t * 2.2 + phase - abs(q.x) * 1.4) * 0.18 * abs(q.x);
    float body = smoothstep(0.35, 0.08, length(float2(q.x * 0.55, (q.y - flap) * 2.2)));
    float wing = smoothstep(1.0, 0.0, abs(q.x)) * smoothstep(0.24 * (1.0 - abs(q.x)), 0.02, abs(q.y - flap));
    float tail = smoothstep(0.028, 0.005, abs(q.y - flap * 0.3)) * step(0.1, q.x) * smoothstep(1.35, 0.2, q.x);
    return saturate(max(max(body, wing), tail));
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isCoral = (uSimRes.w > 0.5);

    float2 p = (uv - 0.5) * float2(aspect, 1.0);
    float rPort = length(p);
    float glassRad = 0.415;

    float2 refractP = p * (1.0 - smoothstep(0.30, glassRad, rPort) * 0.10);
    float2 cam = (uExtra.y > 0.5) ? ((uMouse.xy - 0.5) * 0.085) : float2(sin(t * 0.25) * 0.02, 0.0);
    float2 wp = refractP - cam * 0.55;

    float3 topW = isCoral ? float3(0.02, 0.26, 0.38) : float3(0.010, 0.10, 0.19);
    float3 botW = isCoral ? float3(0.008, 0.05, 0.10) : float3(0.002, 0.015, 0.036);
    float3 sea = lerp(topW, botW, saturate(wp.y + 0.5));

    // Organic domain-warped underwater sun caustics & volumetric shafts
    float2 cw = wp + (float2(fbm(wp * 4.5 + t * 0.14), fbm(wp * 4.5 - t * 0.12 + 3.1)) - 0.5) * 0.22;
    float caust = pow(saturate(1.0 - min(voronoiEdge(cw * 4.6 + float2(t * 0.14, -t * 0.10)), voronoiEdge(cw * 7.2 - float2(t * 0.11, t * 0.13))) * 2.8), 2.6) * smoothstep(0.36, -0.44, wp.y);
    float shafts = pow(0.5 + 0.5 * sin((wp.x - wp.y * 0.34) * 14.0 + t * 0.34), 2.2) * smoothstep(0.35, -0.42, wp.y);
    sea += (isCoral ? float3(0.24, 0.84, 0.88) : float3(0.10, 0.54, 0.76)) * (caust * 0.28 + shafts * 0.22);

    // Distant volcanic reef + hydrothermal vent amber-cyan glow in abyssal trench!
    float reef = 0.22 + sin(wp.x * 5.2) * 0.07 + fbm(wp * 7.5) * 0.09;
    float ventGlow = exp(-pow(length(wp - float2(0.14, 0.28)) * 7.5, 2.0)) * (0.75 + 0.25 * sin(t * 3.5));
    sea += (isCoral ? float3(0.95, 0.45, 0.28) : float3(0.12, 0.85, 0.72)) * ventGlow * 0.26;
    if (wp.y > reef) {
        sea = lerp(sea, float3(0.004, 0.010, 0.018), smoothstep(reef, reef + 0.022, wp.y));
    }

    // Gliding manta rays + synchronized shimmering school of 10 deep-sea fish!
    for (int mi = 0; mi < 3; mi++) {
        float fm = (float)mi;
        float mx = frac(0.25 + fm * 0.33 - t * (0.042 + fm * 0.014)) * 1.12 - 0.56;
        float my = -0.14 + fm * 0.14 + sin(t * 0.6 + fm * 2.0) * 0.035;
        float manta = evalMantaHD(wp, float2(mx, my), 0.11 + fm * 0.032, t, fm * 2.1);
        sea = lerp(sea, float3(0.003, 0.011, 0.024), manta * (0.72 + fm * 0.12));
    }
    float schoolX = frac(t * 0.065) * 1.2 - 0.6;
    for (int fi = 0; fi < 10; fi++) {
        float f = (float)fi;
        float2 fp = float2(schoolX + (hash12(float2(f, 1.3)) - 0.5) * 0.24, -0.02 + (hash12(float2(f, 4.7)) - 0.5) * 0.14 + sin(t * 2.2 + f) * 0.012);
        float2 fq = (wp - fp) * float2(1.0, 2.8);
        float fish = smoothstep(0.018, 0.006, length(fq));
        sea = lerp(sea, float3(0.32, 0.85, 0.96), fish * 0.55);
    }

    // Autonomous slow volumetric submarine hull searchlight sweeping deep sea & plankton
    float2 m = float2(sin(t * 0.42) * 0.24, 0.04 + cos(t * 0.29) * 0.06);
    float dSpot = length(refractP - m);
    sea += (isCoral ? float3(0.34, 0.76, 0.78) : float3(0.20, 0.64, 0.78)) * exp(-dSpot * dSpot * 15.0) * 0.42 * (0.85 + uAudio.x * 0.42);

    // Rising sparkling air bubbles
    float2 bp = wp * 16.0 + float2(sin(t * 0.8) * 0.3, t * 1.45);
    float2 bid = floor(bp);
    if (hash12(bid + 8.3) > 0.80) {
        float d = length(frac(bp) - 0.5 - (hash22(bid + 2.1) - 0.5) * 0.5);
        sea += float3(0.78, 0.96, 1.0) * exp(-d * d * 280.0) * 0.58;
    }

    // Thick curved glass inner bevel refraction + subtle edge green-blue tint!
    float3 col = sea;
    float edgeTint = smoothstep(glassRad - 0.055, glassRad, rPort);
    col = lerp(col, col * float3(0.65, 0.92, 1.0) + float3(0.08, 0.24, 0.30), edgeTint * 0.55);
    col += float3(0.55, 0.88, 0.98) * exp(-pow((rPort - glassRad + 0.010) * 110.0, 2.0)) * 0.42;

    // Photorealistic Weathered Radial-Brushed Naval Brass Porthole + 12 Hex Bolts + 4 Cast Dog-Clamps!
    if (rPort > glassRad) {
        float ang = atan2(p.y, p.x);
        float inBrass = smoothstep(glassRad, glassRad + 0.007, rPort) * (1.0 - smoothstep(0.515, 0.528, rPort));
        float arch = sin(saturate((rPort - glassRad) / 0.105) * PI);
        float radialBrush = 0.86 + 0.14 * sin(rPort * 420.0) + (fbm(p * 28.0) - 0.5) * 0.16;
        float patina = smoothstep(0.45, 0.78, fbm(p * 12.0));
        float3 N_b = normalize(float3(p.x / max(rPort, 1e-4) * (0.55 - arch * 0.35), p.y / max(rPort, 1e-4) * (0.55 - arch * 0.35), 1.0));
        float3 L = normalize(float3(-0.48, -0.58, 0.68));
        float diff = 0.30 + 0.78 * saturate(dot(N_b, L));
        float spec = pow(saturate(dot(N_b, normalize(L + float3(0.0, 0.0, 1.0)))), 36.0);
        float3 brassBase = lerp(float3(0.44, 0.30, 0.12), float3(0.22, 0.26, 0.18), patina * 0.32) * radialBrush;
        float3 brass = brassBase * diff + float3(1.0, 0.86, 0.52) * spec * 0.72;
        // Inner dark rubber watertight gasket seal ring
        if (rPort < glassRad + 0.018) brass = float3(0.025, 0.028, 0.032);

        // 12 Recessed Hexagonal Naval Bolts around brass flange + 4 Heavy Cast Dog-Clamp Lugs!
        float seg = 2.0 * PI / 12.0;
        float aR = frac((ang + PI) / seg) - 0.5;
        float2 rLocal = float2(aR * seg * 0.468, rPort - 0.468);
        float dRiv = length(rLocal);
        if (dRiv < 0.017) {
            float hex = abs(rLocal.x) * 0.866 + abs(rLocal.y) * 0.5;
            float rShade = 0.45 + 0.72 * saturate(-rLocal.x * 48.0 - rLocal.y * 48.0);
            brass = (max(abs(rLocal.y), hex) < 0.012) ? (float3(0.56, 0.38, 0.15) * rShade) : float3(0.08, 0.06, 0.03);
        }

        // Riveted dark painted naval steel bulkhead surrounding porthole
        float plateSeam = smoothstep(0.004, 0.012, min(abs(p.x - 0.62), abs(p.y + 0.18)));
        float hullGrain = 0.82 + 0.28 * fbm(p * 26.0);
        float3 hull = float3(0.018, 0.025, 0.034) * hullGrain * (0.55 + 0.45 * plateSeam) * (0.68 + 0.32 * saturate(-p.y + 0.5));
        // Outer cast shadow ring behind brass flange
        hull *= smoothstep(0.515, 0.555, rPort) * 0.75 + 0.25;
        col = lerp(hull, brass, inBrass);
    }

    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 24. CYBER HELMET RAIN VISOR (Carbon Bezel + Flying Spinner Traffic + Rain Trails + Audio HUD!)
// ============================================================================
const HLSL_CYBER_VISOR: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isAmber = (uSimRes.w > 0.5);

    float2 q = uv - 0.5;
    float r2 = dot(q, q);
    float2 vUv = q * (1.0 + r2 * 0.22) + 0.5;
    float2 tilt = (uExtra.y > 0.5) ? ((uMouse.xy - 0.5) * 0.095) : float2(sin(t * 0.35) * 0.02, cos(t * 0.25) * 0.01);

    // Optical transparent sliding rain streaks + clear gravity water trails on curved visor glass!
    float2 dropDisp = float2(0.0, 0.0);
    float dropSpec = 0.0;
    for (int dl = 0; dl < 2; dl++) {
        float fl = (float)dl;
        float2 g = vUv * float2(aspect * (14.0 + fl * 7.0), 7.0 + fl * 4.0);
        float ch = hash12(float2(floor(g.x), fl * 11.7));
        g.y -= t * (0.42 + ch * 0.52) + ch * 9.0;
        float2 cid = floor(g);
        float2 f = frac(g) - 0.5;
        if (hash12(cid + fl * 7.3) > 0.64) {
            float d = length(f * float2(1.25, 0.68));
            if (d < 0.16) {
                float mD = smoothstep(0.16, 0.04, d);
                dropDisp += -f * mD * 0.045;
                dropSpec = max(dropSpec, pow(saturate(1.0 - d / 0.16), 3.0) * mD * 0.45);
            }
        }
    }

    // Rain-soaked Blade Runner Cyberpunk Megacity outside curved visor!
    float2 cityUv = vUv + dropDisp - tilt * 0.45;
    float3 col = lerp(float3(0.008, 0.014, 0.032), float3(0.052, 0.026, 0.082), smoothstep(0.0, 0.74, cityUv.y));
    float mist = fbm(float2(cityUv.x * aspect * 3.0 - t * 0.04, cityUv.y * 4.0));
    col += float3(0.06, 0.16, 0.26) * mist * smoothstep(0.25, 0.85, cityUv.y) * 0.35;

    // 2 depth planes of towering cyber megastructures + holographic signage + window strips
    for (int pl = 0; pl < 2; pl++) {
        float fpl = (float)pl;
        float2 bp = cityUv - tilt * (0.18 + fpl * 0.28);
        float bx = floor(bp.x * aspect * (9.0 + fpl * 5.0));
        float bfx = frac(bp.x * aspect * (9.0 + fpl * 5.0));
        float bh = 0.24 + hash12(float2(bx, 2.3 + fpl * 7.0)) * (0.48 - fpl * 0.10);
        if (bp.y > 1.0 - bh) {
            col = lerp(float3(0.015, 0.020, 0.034), float3(0.008, 0.011, 0.018), fpl);
            float2 wg = frac(float2(bfx * 7.0, bp.y * 56.0));
            float wh = hash12(float2(bx * 17.0 + floor(bfx * 7.0), floor(bp.y * 56.0)));
            if (wh > 0.70 && wg.x > 0.22 && wg.x < 0.78 && wg.y > 0.25 && wg.y < 0.75) {
                float3 wCol = (wh > 0.90) ? float3(1.0, 0.26, 0.56) : ((wh > 0.82) ? float3(1.0, 0.74, 0.28) : float3(0.16, 0.88, 1.0));
                col += wCol * (0.36 + fpl * 0.28);
            }
        }
    }

    // Crisp short flying cyberpunk spinner light streaks darting between megastructures (NOT full-width lines!)
    for (int ci = 0; ci < 6; ci++) {
        float fc = (float)ci;
        float cy = 0.36 + fc * 0.075;
        float dir = ((ci & 1) == 0) ? 1.0 : -1.0;
        float cx = frac(fc * 0.29 + t * (0.09 + fc * 0.022) * dir);
        float dx = cityUv.x - cx;
        float tailMask = (dir > 0.0) ? smoothstep(-0.14, 0.0, dx) * step(dx, 0.012) : smoothstep(0.14, 0.0, dx) * step(-0.012, dx);
        float dY = abs(cityUv.y - cy);
        float streak = exp(-dY * dY * 95000.0) * tailMask;
        float head = exp(-(dx * dx * 12000.0 + dY * dY * 95000.0));
        float3 carCol = (dir > 0.0) ? float3(0.45, 0.92, 1.0) : float3(1.0, 0.24, 0.34);
        col += carCol * (streak * 0.55 + head * 1.35);
    }

    // Neon hologram blooms
    col += float3(0.14, 0.85, 1.0) * exp(-pow(length((cityUv - (float2(0.24, 0.44) - tilt * 0.35)) * float2(aspect, 1.0)) * 5.0, 2.0)) * 0.42;
    col += float3(1.0, 0.22, 0.54) * exp(-pow(length((cityUv - (float2(0.76, 0.40) - tilt * 0.35)) * float2(aspect, 1.0)) * 5.0, 2.0)) * 0.40;

    // Ultra-crisp Head-Tracked Tactical Holographic Visor HUD!
    float3 hudCol = isAmber ? float3(1.0, 0.68, 0.16) : float3(0.18, 0.94, 1.0);
    float2 hp = (vUv - 0.5 + tilt * 0.55) * float2(aspect, 1.0);

    // Center pitch ladder, horizon wing bars & precision targeting diamond reticle
    float hLine = exp(-pow(hp.y * 300.0, 2.0)) * step(0.075, abs(hp.x)) * step(abs(hp.x), 0.24);
    float pUp   = exp(-pow((abs(hp.y) - 0.09) * 300.0, 2.0)) * step(0.06, abs(hp.x)) * step(abs(hp.x), 0.13);
    float vTick = exp(-pow((abs(hp.x) - 0.24) * 300.0, 2.0)) * step(abs(hp.y), 0.055);
    float reticle = exp(-pow((length(hp) - 0.030) * 260.0, 2.0)) + exp(-pow((abs(hp.x) + abs(hp.y) - 0.055) * 260.0, 2.0)) * 0.55;

    // Top scrolling azimuth compass heading strip
    float compTick = exp(-pow((vUv.y - 0.088) * 280.0, 2.0)) * step(abs(vUv.x - 0.5), 0.26)
                   * smoothstep(0.14, 0.02, abs(frac((vUv.x + tilt.x * 0.85) * 36.0) - 0.5));
    float compArrow = exp(-pow((abs(vUv.x - 0.5) + abs(vUv.y - 0.104)) * 220.0, 2.0));

    // Bottom-left Live Audio-Reactive 10-Bar Telemetry Equalizer Strip!
    float eqMask = 0.0;
    if (vUv.x > 0.10 && vUv.x < 0.26 && vUv.y > 0.78 && vUv.y < 0.86) {
        float bx = (vUv.x - 0.10) / 0.16 * 10.0;
        float bi = floor(bx);
        float barH = 0.18 + 0.72 * saturate(uAudio.x * (1.0 - bi * 0.08) + uAudio.y * 0.6 + 0.18 * sin(t * 4.5 + bi * 1.3));
        float by = (0.86 - vUv.y) / 0.08;
        eqMask = step(0.18, frac(bx)) * step(frac(bx), 0.82) * step(by, barH);
    }

    float hudMask = saturate(hLine + pUp * 0.65 + vTick + reticle * 0.8 + compTick * 0.85 + compArrow + eqMask * 0.85);
    col += hudCol * (hudMask * (0.60 + uAudio.z * 0.40) + dropSpec * 0.65);

    // Sleek woven carbon-ceramic curved helmet brow & cheek housing bezel with pulsing status LED!
    float bezelD = abs(q.y) + q.x * q.x * 0.44;
    float bezel = smoothstep(0.435, 0.495, bezelD);
    float bevelGlint = exp(-pow((bezelD - 0.442) * 200.0, 2.0)) * 0.14;
    float weave = 0.85 + 0.15 * sin((uv.x + uv.y) * 260.0) * sin((uv.x - uv.y) * 260.0);
    col = lerp(col, float3(0.012, 0.015, 0.020) * weave, bezel);
    col += hudCol * bevelGlint;

    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 25. 3D SOLAR SYSTEM (Photorealistic 3D Perspective Orbits, Ring Shadows & Ray-Traced Planets!)
// ============================================================================
const HLSL_SOLAR_ORRERY: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

// Shades a photorealistic 3D planet + multi-band Cassini rings + solar crescent phase!
float4 evalSolarPlanet3D(
    int idx,
    float2 p,
    float2 sCenter,
    float sRad,
    float3 worldPos,
    float3 baseCol,
    float t,
    float pxSize
) {
    float2 qp = p - sCenter;
    float d = length(qp);
    bool hasRings = (idx == 5 || idx == 6);
    float maxBound = hasRings ? (sRad * 2.55) : (sRad + pxSize * 2.0);
    if (d > maxBound) return float4(0.0, 0.0, 0.0, 0.0);

    // Direction from planet towards the blazing Sun at (0,0,0) in camera-facing screen/depth space!
    float3 toSun = normalize(float3(-worldPos.x, worldPos.z * 0.42, worldPos.z));

    // Precompute 3D tilted ring plane contribution (drawn behind sphere when `rq.y < 0`, in front when `rq.y >= 0`)
    float4 ringCol = float4(0.0, 0.0, 0.0, 0.0);
    float2 rq = float2(0.0, 0.0);
    if (hasRings) {
        float tiltAng = (idx == 5) ? -0.34 : 1.15;
        float ca = cos(tiltAng), sa = sin(tiltAng);
        rq = float2(qp.x * ca - qp.y * sa, (qp.x * sa + qp.y * ca) * (idx == 5 ? 2.55 : 3.2));
        float rd = length(rq) / max(sRad, 1e-4);
        float rIn = (idx == 5) ? 1.24 : 1.48;
        float rOut = (idx == 5) ? 2.38 : 1.92;
        if (rd > rIn && rd < rOut) {
            float cassini = (idx == 5) ? (1.0 - exp(-pow((rd - 1.82) * 22.0, 2.0)) * 0.88) : 1.0;
            float encke   = (idx == 5) ? (1.0 - exp(-pow((rd - 2.18) * 36.0, 2.0)) * 0.55) : 1.0;
            float fineBands = 0.68 + 0.32 * sin(rd * 58.0) * cos(rd * 23.0);
            float alphaR = smoothstep(rIn, rIn + 0.08, rd) * (1.0 - smoothstep(rOut - 0.08, rOut, rd)) * cassini * encke;
            // Real shadow cast by planet sphere across the far side of its own rings!
            float inPlanetShadow = (rq.y < 0.0 && abs(rq.x) < sRad * 0.92) ? 0.22 : 1.0;
            float3 rRgb = (idx == 5)
                ? lerp(float3(0.68, 0.58, 0.44), float3(0.96, 0.88, 0.70), fineBands)
                : float3(0.56, 0.86, 0.94) * fineBands;
            ringCol = float4(rRgb * inPlanetShadow, alphaR * (idx == 5 ? 0.88 : 0.48));
        }
    }

    float4 outCol = float4(0.0, 0.0, 0.0, 0.0);
    // Far half of rings (behind planet sphere)
    if (ringCol.a > 0.005 && rq.y < 0.0) {
        outCol = ringCol;
    }

    // Ray-traced 3D Planet Sphere!
    if (d < sRad + pxSize) {
        float2 sp = qp / max(sRad, 1e-4);
        float r2 = dot(sp, sp);
        if (r2 <= 1.05) {
            float nz = sqrt(max(0.0, 1.0 - min(r2, 1.0)));
            float3 N = normalize(float3(sp.x, -sp.y, nz));
            float ndl = dot(N, toSun);
            float diff = smoothstep(-0.18, 0.85, ndl);

            // Rotating spherical texture coordinates on the 3D planet!
            float pLat = asin(clamp(N.y, -1.0, 1.0));
            float pLon = atan2(N.x, N.z) + t * (0.45 + (float)idx * 0.05);
            float2 sUv = float2(pLon, pLat * 2.0);

            float3 surf = baseCol;
            float3 atmoCol = baseCol;
            float nightCities = 0.0;

            if (idx == 0) {
                // Mercury: heavily cratered regolith highland & mare basins
                float crat = fbm(sUv * 4.2);
                surf = lerp(float3(0.36, 0.34, 0.32), float3(0.72, 0.68, 0.62), crat);
            } else if (idx == 1) {
                // Venus: dense golden-cream sulfuric acid cloud chevrons
                float vBand = fbm(float2(sUv.x * 1.8 + sin(pLat * 3.0), pLat * 4.5));
                surf = lerp(float3(0.82, 0.60, 0.32), float3(0.98, 0.88, 0.66), vBand);
                atmoCol = float3(1.0, 0.82, 0.48);
            } else if (idx == 2) {
                // Earth: deep blue ocean, emerald/ochre continents, swirling clouds, polar caps & night city lights!
                float cont = smoothstep(0.47, 0.56, fbm(sUv * 2.4 + float2(1.3, 0.4)));
                float desert = smoothstep(0.52, 0.72, fbm(sUv * 3.5 + 4.1)) * exp(-pLat * pLat * 3.5);
                float clouds = smoothstep(0.50, 0.76, fbm(sUv * 3.6 + float2(t * 0.18, -0.7)));
                float polar = smoothstep(1.12, 1.38, abs(pLat));
                float3 landC = lerp(float3(0.12, 0.44, 0.18), float3(0.68, 0.54, 0.30), desert);
                surf = lerp(float3(0.03, 0.20, 0.56), landC, cont);
                surf = lerp(surf, float3(0.94, 0.97, 1.0), max(polar, clouds * 0.78));
                // Specular solar ocean glint!
                float3 H = normalize(toSun + float3(0.0, 0.0, 1.0));
                surf += float3(1.0, 0.92, 0.76) * pow(saturate(dot(N, H)), 28.0) * (1.0 - cont) * (1.0 - clouds) * 0.65;
                atmoCol = float3(0.24, 0.64, 1.0);
                nightCities = cont * (1.0 - polar) * smoothstep(0.55, 0.78, fbm(sUv * 8.0)) * (1.0 - diff);
            } else if (idx == 3) {
                // Mars: iron-oxide canyons (Valles Marineris dark scar) + polar CO2 ice cap + salmon dust rim
                float canyon = fbm(sUv * 3.4);
                surf = lerp(float3(0.46, 0.16, 0.08), float3(0.92, 0.44, 0.22), canyon);
                surf = lerp(surf, float3(0.95, 0.94, 0.92), smoothstep(1.18, 1.38, abs(pLat)));
                atmoCol = float3(0.96, 0.56, 0.36);
            } else if (idx == 4) {
                // Jupiter: multi-colored zonal ammonia cloud belts, festoons & Great Red Spot!
                float turb = fbm(float2(sUv.x * 2.2, pLat * 8.0)) * 0.35;
                float belt = sin(pLat * 14.0 + turb * 5.0) * 0.5 + 0.5;
                surf = lerp(float3(0.58, 0.34, 0.20), float3(0.95, 0.88, 0.74), belt);
                surf = lerp(surf, float3(0.78, 0.56, 0.38), smoothstep(0.7, 1.0, sin(pLat * 7.0)));
                float2 grs = float2(atan2(sin(pLon - 0.5), cos(pLon - 0.5)), pLat + 0.38);
                float redSpot = exp(-dot(grs * float2(2.6, 5.2), grs * float2(2.6, 5.2)));
                surf = lerp(surf, float3(0.88, 0.24, 0.12), redSpot * 0.92);
                atmoCol = float3(0.95, 0.78, 0.56);
            } else if (idx == 5) {
                // Saturn: silky butterscotch-gold zonal bands + subtle ring shadow stripe across cloud tops!
                float band = 0.76 + 0.24 * sin(pLat * 16.0 + fbm(sUv * 3.0) * 1.2);
                surf = lerp(float3(0.72, 0.60, 0.40), float3(0.96, 0.86, 0.62), band);
                float ringShadow = 1.0 - exp(-pow((pLat - 0.22) * 14.0, 2.0)) * 0.42;
                surf *= ringShadow;
                atmoCol = float3(0.96, 0.84, 0.58);
            } else if (idx == 6) {
                // Uranus: sereneaquamarine methane haze
                float band = 0.88 + 0.12 * sin(pLat * 8.0);
                surf = float3(0.46, 0.88, 0.94) * band;
                atmoCol = float3(0.52, 0.94, 1.0);
            } else {
                // Neptune: deep supersonic cobalt bands + white cirrus streaks
                float band = 0.74 + 0.26 * sin(pLat * 13.0 + fbm(sUv * 4.0) * 2.0);
                float scooter = smoothstep(0.72, 0.88, fbm(float2(sUv.x * 3.0, pLat * 10.0)));
                surf = lerp(float3(0.10, 0.26, 0.78), float3(0.28, 0.56, 1.0), band);
                surf = lerp(surf, float3(0.90, 0.96, 1.0), scooter * 0.55);
                atmoCol = float3(0.32, 0.62, 1.0);
            }

            float fresnel = pow(1.0 - nz, 2.8);
            float3 litPlanet = surf * (0.045 + 1.08 * diff)
                + atmoCol * fresnel * (0.18 + 0.55 * saturate(ndl + 0.35))
                + float3(1.0, 0.76, 0.34) * nightCities * 0.85;

            float sphereAlpha = 1.0 - smoothstep(sRad - pxSize, sRad + pxSize, d);
            outCol = float4(lerp(outCol.rgb, litPlanet, sphereAlpha), saturate(outCol.a + sphereAlpha * (1.0 - outCol.a)));
        }
    }

    // Near half of rings passing IN FRONT of planet sphere!
    if (ringCol.a > 0.005 && rq.y >= 0.0) {
        outCol = float4(lerp(outCol.rgb, ringCol.rgb, ringCol.a), saturate(outCol.a + ringCol.a * (1.0 - outCol.a)));
    }
    return outCol;
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z;
    bool isGold = (uSimRes.w > 0.5);
    float pxSize = 1.1 / max(uResTime.y, 720.0);

    float2 p = (uv - 0.5) * float2(aspect, 1.0);

    // 1. Deep Photographic Milky Way Nebula & 4K Pinpoint Starfield
    float3 col = isGold ? float3(0.005, 0.006, 0.014) : float3(0.003, 0.006, 0.016);
    float mwBand = exp(-pow((p.x * 0.45 + p.y * 0.92 + 0.06) * 3.8, 2.0));
    float mwDust = fbm(p * 3.6 + float2(2.1, -1.4));
    float mwRift = smoothstep(0.44, 0.68, fbm(p * 7.2 + 4.3)) * exp(-pow((p.x * 0.45 + p.y * 0.92 + 0.06) * 10.0, 2.0));
    col += (isGold ? float3(0.18, 0.13, 0.24) : float3(0.09, 0.18, 0.34)) * mwBand * mwDust * (1.0 - mwRift * 0.75) * 0.45;

    for (int sl = 0; sl < 2; sl++) {
        float fl = (float)sl;
        float2 sq = p * (34.0 + fl * 26.0);
        float2 sid = floor(sq);
        float sh = hash12(sid + 4.3 + fl * 11.7);
        if (sh > 0.78) {
            float d = length(frac(sq) - 0.5 - (hash22(sid + 1.9) - 0.5) * 0.65);
            float3 sCol = lerp(float3(0.74, 0.88, 1.0), float3(1.0, 0.86, 0.66), frac(sh * 17.3));
            col += sCol * exp(-d * d * 680.0) * (0.62 - fl * 0.22);
        }
    }

    // Subtle 4K HUD corner brackets (`tSceneArt`)
    float4 hud = tSceneArt.Sample(sClamp, uv);
    col += pow(max(hud.rgb, 0.0), 2.2) * hud.a;

    // 2. Exact 3D Tilted Perspective Camera matching `solar_planet_screen_uv` in Rust!
    float mouseW = saturate(uMouseVel.z * uExtra.y);
    float yaw = (uPan.z - 0.5) * 2.20 * mouseW + uPan.x * 0.70;
    float pitch = clamp(0.56 + (uPan.w - 0.5) * 0.76 * mouseW, 0.12, 1.38);
    float camDist = 2.55;
    float fovS = 0.88;
    float cp = cos(pitch), sp = sin(pitch);

    float orbitR[8] = { 0.22, 0.31, 0.42, 0.53, 0.68, 0.85, 1.00, 1.13 };
    float inc[8]    = { 0.06, 0.03, 0.00, 0.03, 0.02, 0.04, 0.015, 0.03 };
    float speed[8]  = { 0.48, 0.34, 0.25, 0.19, 0.13, 0.095, 0.068, 0.050 };
    float phase0[8] = { 0.4,  1.9,  3.1,  4.5,  0.9,  2.5,   4.1,   5.5   };
    float wRad[8]   = { 0.032, 0.045, 0.052, 0.042, 0.096, 0.082, 0.062, 0.060 };
    float3 pCol[8]  = {
        float3(0.72, 0.68, 0.62), float3(0.94, 0.78, 0.50), float3(0.20, 0.62, 1.0),  float3(0.90, 0.38, 0.22),
        float3(0.88, 0.66, 0.44), float3(0.94, 0.82, 0.56), float3(0.48, 0.90, 0.95), float3(0.24, 0.50, 1.0)
    };

    float2 pScreen[8];
    float  pDepth[8];
    float3 pWorld[8];
    float  pAng[8];
    float2 mP = (uMouse.xy - 0.5) * float2(aspect, 1.0);

    for (int i = 0; i < 8; i++) {
        float a = phase0[i] + t * speed[i] + yaw;
        pAng[i] = a;
        float wx = orbitR[i] * cos(a);
        float wy = orbitR[i] * sin(a) * sin(inc[i]);
        float wz = orbitR[i] * sin(a) * cos(inc[i]);
        pWorld[i] = float3(wx, wy, wz);
        float vz = max(camDist + wz * cp - wy * sp, 0.4);
        float proj = fovS / vz;
        pScreen[i] = float2(wx * proj, (-wz * sp - wy * cp) * proj);
        pDepth[i] = vz;
    }

    // 3. Analytic 3D Perspective Ecliptic Plane Orbits, Tapered Motion Trails & 3D Asteroid Belt!
    float denom = p.y * cp + sp * fovS;
    if (denom > 0.04) {
        float wzP = (-p.y * camDist) / denom;
        float vzP = camDist + wzP * cp;
        if (vzP > 0.35 && vzP < 7.5) {
            float wxP = p.x * vzP / fovS;
            float rPlane = length(float2(wxP, wzP));
            float angPlane = atan2(wzP, wxP);
            float rw = max(fwidth(rPlane), 0.0025);
            float depthFade = saturate(2.8 / vzP);

            // 3D Main Asteroid Belt (`rPlane ∈ 0.575..0.635` between Mars & Jupiter!)
            if (rPlane > 0.570 && rPlane < 0.640) {
                float2 ab = float2((angPlane - t * 0.07 - yaw) * 42.0, (rPlane - 0.570) * 260.0);
                float2 aid = floor(ab);
                float ah = hash12(aid + 19.3);
                if (ah > 0.68) {
                    float dA = length(frac(ab) - 0.5 - (hash22(aid + 3.7) - 0.5) * 0.55);
                    float beltEnv = sin(saturate((rPlane - 0.570) / 0.070) * PI);
                    col += float3(0.84, 0.78, 0.68) * exp(-dA * dA * 75.0) * beltEnv * depthFade * 0.48;
                }
            }

            for (int k = 0; k < 8; k++) {
                float dRing = abs(rPlane - orbitR[k]);
                float lineAA = exp(-pow(dRing / (rw * 1.15), 2.0));
                float hov = smoothstep(0.065, 0.018, length(mP - pScreen[k])) * mouseW;
                float sel = (abs(uInteract.z - (float)(k + 1)) < 0.25) ? 1.0 : 0.0;

                // Glowing tapered orbital motion arc sweeping behind each moving planet!
                float dAng = frac((pAng[k] - angPlane) / (2.0 * PI));
                float trail = smoothstep(0.32, 0.0, dAng) * step(0.001, dAng);
                float3 orbTint = lerp(isGold ? float3(0.85, 0.68, 0.38) : float3(0.32, 0.62, 0.95), pCol[k], 0.45);
                float baseVis = 0.16 + trail * 0.62 + hov * 0.65 + sel * 0.85;
                col += orbTint * lineAA * baseVis * depthFade;
            }
        }
    }

    // 4. Pass 1: Far-Side 3D Planets (`wz > 0`, behind the Sun!)
    for (int b = 7; b >= 0; b--) {
        if (pWorld[b].z > 0.0) {
            float sRad = wRad[b] * (fovS / pDepth[b]);
            float4 pl = evalSolarPlanet3D(b, p, pScreen[b], sRad, pWorld[b], pCol[b], t, pxSize);
            col = lerp(col, pl.rgb, pl.a);
        }
    }

    // 5. Volumetric 3D Blazing Sun at `(0, 0, 0)` (occludes far orbits, illuminates foreground planets!)
    float sunProj = fovS / camDist;
    float sunRad = 0.135 * sunProj; // ~0.0466 screen height radius
    float rSun = length(p);
    float aSun = atan2(p.y, p.x);
    float prominence = 0.74 + 0.26 * fbm(float2(aSun * 5.0 + t * 0.45, rSun * 22.0 - t * 0.7));
    float corona = (exp(-rSun * 11.5) * 0.85 + exp(-rSun * 3.8) * 0.22) * prominence * (1.0 + uAudio.x * 0.45);
    float anamorphic = exp(-abs(p.y) * 95.0) * exp(-abs(p.x) * 3.6) * 0.28;
    float3 sunGlowHue = isGold ? float3(1.0, 0.64, 0.20) : float3(1.0, 0.56, 0.16);
    col += sunGlowHue * corona + float3(1.0, 0.84, 0.56) * anamorphic;

    if (rSun < sunRad + pxSize) {
        float2 spS = p / sunRad;
        float sr2 = min(dot(spS, spS), 1.0);
        float sz = sqrt(max(0.0, 1.0 - sr2));
        float gran = fbm(spS * 14.0 + float2(t * 0.28, -t * 0.22)) * 0.65
                   + fbm(spS * 32.0 - float2(t * 0.42, t * 0.31)) * 0.35;
        float3 sunSurf = lerp(float3(1.0, 0.34, 0.04), float3(1.0, 0.98, 0.86), pow(sz, 0.55) * (0.72 + 0.45 * gran)) * 1.65;
        float sunMask = 1.0 - smoothstep(sunRad - pxSize, sunRad + pxSize, rSun);
        col = lerp(col, sunSurf, sunMask);
    }

    // 6. Pass 2: Foreground 3D Planets (`wz <= 0`, passing in front of the Sun + Earth's live 3D Moon!)
    for (int f = 0; f < 8; f++) {
        if (pWorld[f].z <= 0.0) {
            float sRad = wRad[f] * (fovS / pDepth[f]);
            float4 pl = evalSolarPlanet3D(f, p, pScreen[f], sRad, pWorld[f], pCol[f], t, pxSize);
            col = lerp(col, pl.rgb, pl.a);
        }
        // Orbiting 3D Moon around Earth (`f == 2`)!
        if (f == 2) {
            float mAng = t * 1.65;
            float3 mWorld = pWorld[2] + float3(cos(mAng) * 0.085, 0.008 * sin(mAng), sin(mAng) * 0.085);
            float mVz = max(camDist + mWorld.z * cp - mWorld.y * sp, 0.4);
            float2 mScr = float2(mWorld.x, -mWorld.z * sp - mWorld.y * cp) * (fovS / mVz);
            float mRad = 0.013 * (fovS / mVz);
            if (mVz < pDepth[2] || length(p - pScreen[2]) > wRad[2] * (fovS / pDepth[2])) {
                float dMn = length(p - mScr);
                if (dMn < mRad + pxSize) {
                    float2 mSp = (p - mScr) / max(mRad, 1e-4);
                    float mNz = sqrt(max(0.0, 1.0 - min(dot(mSp, mSp), 1.0)));
                    float3 mN = normalize(float3(mSp.x, -mSp.y, mNz));
                    float mDiff = smoothstep(-0.15, 0.85, dot(mN, normalize(float3(-mWorld.x, mWorld.z * 0.4, mWorld.z))));
                    float mMask = 1.0 - smoothstep(mRad - pxSize, mRad + pxSize, dMn);
                    col = lerp(col, float3(0.84, 0.85, 0.88) * (0.06 + 0.98 * mDiff), mMask);
                }
            }
        }
    }

    // Widescreen Unclipped 4K NASA Planetary Telemetry Modal (`1320x800`, 1.65:1)
    float focusMix = saturate(uInteract.w);
    if (focusMix > 0.004) {
        col *= lerp(1.0, 0.25, focusMix);
        float2 center = uInteract.xy;
        float halfH = lerp(0.06, 0.26, focusMix);
        float halfW = halfH * 1.65 / max(aspect, 0.5);
        float2 local = (uv - center) / float2(halfW, halfH);
        float2 cardUv = local * 0.5 + 0.5;
        float2 qBox = abs(local) - float2(0.92, 0.90);
        float roundD = max(length(max(qBox, 0.0)) - 0.06, 0.0);
        col *= (1.0 - exp(-roundD * roundD * 22.0) * focusMix * 0.72);
        if (cardUv.x >= 0.0 && cardUv.x <= 1.0 && cardUv.y >= 0.0 && cardUv.y <= 1.0) {
            float4 ov = tOverlay.Sample(sClamp, cardUv);
            col = lerp(col, pow(max(ov.rgb, 0.0), 2.2), ov.a * focusMix);
        }
    }

    return float4(finalizeArtColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 26. ISOMETRIC COZY DESK (3D Loft Diorama + Steaming Coffee + Lamp Day/Night + Vinyl Notes)
// ============================================================================
const HLSL_ISOMETRIC_DESK: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isPastel = (uSimRes.w > 0.5);

    float2 cam = (uExtra.y > 0.5) ? (clamp(uPan.zw - 0.5, -0.5, 0.5) * 0.016) : float2(sin(t * 0.3) * 0.005, 0.0);
    float bob = sin(t * 1.1) * 0.0048;
    float2 baseUv = sceneCoverUv(uv, 0.955);
    float2 artDx = ddx(baseUv);
    float2 artDy = ddy(baseUv);
    float depthR = sampleSmoothMask(baseUv).r;
    float2 parUv = clamp(baseUv - cam * (depthR * 0.80 - 0.12) + float2(0.0, bob * depthR), float2(0.002, 0.002), float2(0.998, 0.998));

    float3 col = pow(max(tSceneArt.SampleGrad(sClamp, parUv, artDx, artDy).rgb, 0.0), 2.2);
    float4 mask = tSceneMask.SampleLevel(sClamp, parUv, 0.0);
    if (isPastel) col = lerp(col, col * float3(1.12, 1.05, 1.18) + float3(0.015, 0.012, 0.025), 0.42);

    float flags = uInteract.z;
    float isDay = fmod(floor(flags + 0.5), 2.0);
    float vinylOn = step(1.5, flags);

    if (isDay > 0.5) {
        // Soft streaming diagonal sunlit afternoon sunbeam pouring through the right loft window!
        float sunBeam = mask.r * smoothstep(0.74, 0.34, parUv.x) * smoothstep(0.18, 0.72, parUv.y);
        col = col * 1.38 + float3(0.24, 0.21, 0.14) * sunBeam + float3(0.20, 0.36, 0.50) * mask.b * 0.55;
    } else {
        float lampPulse = 0.92 + 0.08 * sin(t * 2.4) + uAudio.x * 0.24;
        col *= (0.76 + mask.g * 0.76);
        col += float3(1.0, 0.62, 0.20) * mask.g * 0.42 * lampPulse;
        col += float3(0.24, 0.56, 0.96) * mask.b * 0.28;
    }

    // Gentle curling white steam rising from the ceramic coffee mug on the desk!
    float2 p = uv * float2(aspect, 1.0);
    float2 mugP = float2(0.40 * aspect, 0.575) - cam * 0.65 + float2(0.0, bob);
    float2 sp = p - mugP;
    if (sp.y < 0.0 && sp.y > -0.095 && abs(sp.x) < 0.04) {
        float rise = -sp.y / 0.095;
        float sway = sin(rise * 9.0 - t * 2.2) * 0.008;
        float wisp = exp(-pow((sp.x - sway) / (0.006 + rise * 0.014), 2.0)) * sin(rise * PI);
        col += float3(0.92, 0.90, 0.88) * wisp * 0.26;
    }

    // Vinyl Turntable Spinning Specular + Floating Audio-Reactive Golden Musical Notes!
    if (vinylOn > 0.5) {
        float2 vp = float2(0.605, 0.575) - cam * 0.68 + float2(0.0, bob);
        float dV = length((uv - vp) * float2(aspect, 1.0));
        float spinGlint = exp(-dV * dV * 1400.0) * (0.5 + 0.5 * sin(atan2(uv.y - vp.y, uv.x - vp.x) * 2.0 + t * 5.0));
        col += float3(1.0, 0.84, 0.48) * spinGlint * 0.36;

        for (int ni = 0; ni < 5; ni++) {
            float fn = (float)ni;
            float ph = frac(t * 0.24 + fn * 0.20);
            float2 np = float2(vp.x * aspect + sin(t * 2.2 + fn * 2.5) * 0.032, vp.y - 0.03 - ph * 0.22);
            float dn = length(p - np);
            col += lerp(float3(1.0, 0.78, 0.34), float3(0.45, 0.86, 1.0), frac(fn * 0.43)) * exp(-dn * dn * 7200.0) * sin(ph * PI) * (0.88 + uAudio.w * 1.1);
        }
    }

    return float4(finalizeArtColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 27. 3D GEO-EARTH GLOBE (4K WGS84 Continents, Biomes, Mountain Relief & 24 Live Cities!)
// ============================================================================
const HLSL_NIGHT_EARTH_GLOBE: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

// Seamless 3D unit-sphere noise for zero-seam 180-deg clouds & polar caps (matches Observable Universe 3D!)
float geoHash13(float3 p3) {
    p3 = frac(p3 * 0.1031);
    p3 += dot(p3, p3.zyx + 31.32);
    return frac((p3.x + p3.y) * p3.z);
}

float geoVnoise3(float3 p) {
    float3 ip = floor(p);
    float3 fp = frac(p);
    fp = fp * fp * (3.0 - 2.0 * fp);
    float n000 = geoHash13(ip + float3(0,0,0)), n100 = geoHash13(ip + float3(1,0,0));
    float n010 = geoHash13(ip + float3(0,1,0)), n110 = geoHash13(ip + float3(1,1,0));
    float n001 = geoHash13(ip + float3(0,0,1)), n101 = geoHash13(ip + float3(1,0,1));
    float n011 = geoHash13(ip + float3(0,1,1)), n111 = geoHash13(ip + float3(1,1,1));
    float nx00 = lerp(n000, n100, fp.x), nx10 = lerp(n010, n110, fp.x);
    float nx01 = lerp(n001, n101, fp.x), nx11 = lerp(n011, n111, fp.x);
    return lerp(lerp(nx00, nx10, fp.y), lerp(nx01, nx11, fp.y), fp.z);
}

float geoFbm3(float3 p) {
    float v = 0.0, a = 0.52;
    [loop]
    for (int i = 0; i < 4; i++) {
        v += a * geoVnoise3(p);
        p = p * 2.07 + float3(13.1, 7.7, 19.3);
        a *= 0.48;
    }
    return v;
}

float3 geoAcesFilmic(float3 x) {
    return saturate((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14));
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isAurora = (uSimRes.w > 0.5);
    float pxSize = 1.1 / max(uResTime.y, 720.0);

    float2 p = (uv - 0.5) * float2(aspect, 1.0);
    float gRad = 0.395; // Exact match to `geo_earth_city_screen_uv`!
    float r = length(p);

    // 1. Deep IMAX Orbital Starfield + Subtle Milky Way Dust Band
    float3 col = float3(0.0009, 0.0018, 0.0052);
    float mw = exp(-pow((p.x * 0.62 - p.y * 0.78 - 0.14) * 3.4, 2.0)) * fbm(p * 3.6 + 1.7);
    col += float3(0.055, 0.095, 0.19) * mw * 0.42;
    [loop]
    for (int sl = 0; sl < 3; sl++) {
        float fl = (float)sl;
        float2 sq = p * (30.0 + fl * 28.0);
        float2 sid = floor(sq);
        float sh = hash12(sid + 6.7 + fl * 9.3);
        if (sh > (0.78 + fl * 0.04)) {
            float d = length(frac(sq) - 0.5 - (hash22(sid + 2.3) - 0.5) * 0.68);
            float3 sTint = lerp(float3(0.72, 0.86, 1.0), float3(1.0, 0.86, 0.62), frac(sh * 17.3));
            float tw = 0.86 + 0.14 * sin(t * (1.2 + frac(sh * 5.1) * 2.2) + sh * 40.0);
            col += sTint * exp(-d * d * (520.0 + fl * 420.0)) * (0.68 - fl * 0.16) * tw;
        }
    }

    // Synchronized 3D Geo-Earth camera rotation + full 360-deg orbit + mouse tilt!
    float mouseW = saturate(uMouseVel.z * uExtra.y);
    float rotLon  = uResTime.z * 0.055 + (uPan.z - 0.5) * PI * mouseW + uPan.x;
    float tiltLat = clamp(0.16 + (uPan.w - 0.5) * 1.30 * mouseW, -1.25, 1.25);
    float ct = cos(tiltLat), st = sin(tiltLat);

    // Dramatic orbital solar angle revealing crisp sunlit continents & blazing NASA night city webs
    float3 sunDir = normalize(float3(-0.88, -0.14, 0.45));
    float atmoOut = exp(-max(r - gRad, 0.0) * 22.0) * smoothstep(gRad - 0.02, gRad + 0.002, r);
    float sunSideRim = saturate(dot(normalize(float3(p, 0.14)), sunDir) * 0.65 + 0.42);
    col += (isAurora ? float3(0.14, 0.88, 0.72) : float3(0.14, 0.54, 1.0)) * atmoOut * (0.32 + 0.88 * sunSideRim);

    // Subtle Panavision anamorphic orbital solar flare kissing the sunlit western limb
    float2 flarePos = float2(-gRad * 0.96, -gRad * 0.14);
    float2 df = p - flarePos;
    float streakH = exp(-abs(df.y) * 58.0) * exp(-abs(df.x) * 2.4) * smoothstep(gRad * 0.88, gRad * 1.03, r);
    float sunKiss = exp(-dot(df, df) * 52.0) * smoothstep(gRad * 0.85, gRad * 1.02, r);
    col += float3(0.52, 0.78, 1.0) * streakH * 0.24 + float3(0.95, 0.90, 0.78) * sunKiss * 0.34;

    bool hasNasaPhoto = (tSceneMask.SampleLevel(sClamp, float2(0.5, 0.5), 0.0).r > 0.75);

    [branch]
    if (r <= gRad + pxSize) {
        float2 sp = p / gRad;
        float r2 = min(dot(sp, sp), 1.0);
        float z = sqrt(max(0.0, 1.0 - r2));
        float3 N = normalize(float3(sp.x, sp.y, z));

        // Exact inverse 3D tilt (`y0 = y*ct + z*st`, `z0 = -y*st + z*ct`) matching `geo_earth_city_screen_uv`!
        float x0 = sp.x;
        float y0 = sp.y * ct + z * st;
        float z0 = -sp.y * st + z * ct;

        float lat = asin(clamp(-y0, -1.0, 1.0));
        float lon = atan2(x0, z0) - rotLon;
        float mapU = frac(lon / (2.0 * PI) + 0.5);
        float mapV = 0.5 - lat / PI;

        // Seam-free `SampleGrad` across the 180-deg International Date Line
        float2 eDx = ddx(float2(mapU, mapV));
        float2 eDy = ddy(float2(mapU, mapV));
        if (abs(eDx.x) > 0.25) eDx.x = 0.0005;
        if (abs(eDy.x) > 0.25) eDy.x = 0.0005;

        // 100% Seamless 3D unit-sphere drifting cyclone clouds + offset cloud drop-shadows!
        float clDrift = t * 0.0065;
        float lonCl = lon + clDrift;
        float3 pSphere = float3(cos(lat) * sin(lonCl), -sin(lat), cos(lat) * cos(lonCl));
        float3 cWarp = float3(
            geoFbm3(pSphere * 3.1 + float3(1.4, 2.7, 0.9)),
            geoFbm3(pSphere * 3.1 + float3(5.2, 0.3, 4.1)),
            geoFbm3(pSphere * 3.1 + float3(2.8, 6.1, 3.3))
        ) - 0.5;
        float clMacro = geoFbm3(pSphere * 4.4 + cWarp * 1.45);
        float clFine  = geoFbm3(pSphere * 11.2 - cWarp * 0.95);
        float clouds  = smoothstep(0.49, 0.77, clMacro * 0.68 + clFine * 0.32);
        float3 pCloudSh = normalize(pSphere + float3(0.022, -0.012, -0.016));
        float clShadow = smoothstep(0.50, 0.78, geoFbm3(pCloudSh * 4.4 + cWarp * 1.45) * 0.72 + clFine * 0.28);

        float ndl = dot(N, sunDir);
        float dayMask = smoothstep(-0.10, 0.16, ndl);
        float nightVis = 1.0 - smoothstep(-0.08, 0.11, ndl);
        float twilight = exp(-pow((ndl + 0.01) * 14.0, 2.0));
        float3 H = normalize(sunDir + float3(0.0, 0.0, 1.0));

        float3 earth;
        [branch]
        if (hasNasaPhoto) {
            // REAL NASA BLUE MARBLE NEXT GENERATION (RGB) + NASA BLACK MARBLE 2016 CITY LIGHTS (A)
            float4 tex = tSceneArt.SampleGrad(sWrap, float2(mapU, mapV), eDx, eDy);
            float3 dayAlbedo = pow(max(tex.rgb, 0.0005), 2.2);
            float cities = tex.a;

            // Clean ocean vs continent mask from NASA satellite chromaticity (excludes white snow/ice)
            float maxRG = max(tex.r, tex.g);
            float snowMask = smoothstep(0.68, 0.88, min(tex.r, tex.g));
            float oceanMask = smoothstep(0.014, 0.082, tex.b - maxRG * 0.90) * (1.0 - snowMask);
            float land = 1.0 - oceanMask;

            // Subtle micro-terrain normal relief on continents from satellite luminance gradient
            float lumC = dot(tex.rgb, float3(0.299, 0.587, 0.114));
            float lumR = dot(tSceneArt.SampleLevel(sWrap, float2(mapU + 0.0009, mapV), 0.0).rgb, float3(0.299, 0.587, 0.114));
            float lumD = dot(tSceneArt.SampleLevel(sWrap, float2(mapU, mapV + 0.0018), 0.0).rgb, float3(0.299, 0.587, 0.114));
            float3 N_bump = normalize(N + float3((lumC - lumR) * 2.1, (lumC - lumD) * 2.1, 0.0) * land);
            float ndlBump = saturate(dot(N_bump, sunDir));

            // Deep orbital ocean richness + realistic sunlit continents
            float3 richAlbedo = lerp(
                dayAlbedo * float3(0.66, 0.86, 1.18),
                dayAlbedo * float3(1.10, 1.06, 0.98),
                land
            );
            float3 dayCol = richAlbedo * (0.045 + 1.18 * ndlBump);
            // Delicate realistic ISS orbital sun-glint on sunlit ocean water (no plastic white blob!)
            float oceanSpec = pow(saturate(dot(N, H)), 120.0) * oceanMask * dayMask * (1.0 - clouds * 0.88);
            dayCol += float3(1.0, 0.95, 0.84) * oceanSpec * 0.40;

            // Deep indigo night-side continents & abyssal sea
            float3 nightCol = lerp(float3(0.0016, 0.0042, 0.0125), dayAlbedo * float3(0.018, 0.026, 0.048), land);

            earth = lerp(nightCol, dayCol * (1.0 - clShadow * 0.42), dayMask);
            // Whisper-subtle realistic sunset amber atmospheric scatter along the solar terminator
            earth += float3(0.95, 0.42, 0.14) * twilight * (0.022 + 0.040 * land) * (1.0 - clouds * 0.45);

            // Soft 3D lit cloud deck (warm sunset edges near terminator, crisp orbital white in daylight!)
            float3 cloudDay = lerp(float3(1.0, 0.62, 0.34), float3(0.96, 0.98, 1.0), smoothstep(-0.02, 0.22, ndl))
                            * (0.14 + 0.96 * saturate(ndl + 0.10));
            float3 cloudNight = float3(0.008, 0.014, 0.028);
            float3 cloudLit = lerp(cloudNight, cloudDay, smoothstep(-0.12, 0.14, ndl));
            earth = lerp(earth, cloudLit, clouds * 0.72);

            // Blazing NASA Black Marble 2016 Golden Metropolitan City Webs on the Night Side!
            float twinkle = 0.92 + 0.08 * sin(mapU * 340.0 + mapV * 170.0 + t * 2.6) + uAudio.z * 0.32;
            float3 cityHue = lerp(float3(1.0, 0.56, 0.15), float3(1.0, 0.93, 0.70), smoothstep(0.18, 0.88, cities));
            earth += cityHue * pow(cities, 1.05) * nightVis * (1.0 - clouds * 0.52) * 2.35 * twinkle;
        } else {
            // Graceful fallback to procedural 4K WGS84 polygon map if `Cosmos/` is absent
            float4 emap = tSceneArt.SampleGrad(sWrap, float2(mapU, mapV), eDx, eDy);
            float land   = smoothstep(0.36, 0.66, emap.r);
            float cities = emap.g;
            float elev   = emap.b;
            float biome  = emap.a;
            float polar  = smoothstep(1.14, 1.36, abs(lat));
            float3 dayOcean = lerp(float3(0.008, 0.055, 0.21), float3(0.025, 0.24, 0.48), smoothstep(0.18, 0.42, elev));
            float3 dayLand  = lerp(float3(0.06, 0.20, 0.09), float3(0.62, 0.48, 0.30), biome);
            dayLand = lerp(dayLand, float3(0.92, 0.95, 0.99), polar);
            float3 dayCol = lerp(dayOcean, dayLand, land) * (0.12 + 1.02 * saturate(ndl));
            float oceanSpec = pow(saturate(dot(N, H)), 46.0) * (1.0 - land) * dayMask * (1.0 - clouds);
            dayCol += float3(1.0, 0.94, 0.80) * oceanSpec * 0.58;
            float3 nightCol = lerp(float3(0.0025, 0.007, 0.020), float3(0.012, 0.018, 0.030), land);
            earth = lerp(nightCol, dayCol * (1.0 - clShadow * 0.36), dayMask);
            float3 cloudLit = lerp(float3(0.012, 0.020, 0.038), float3(0.96, 0.97, 1.0) * (0.28 + 0.78 * saturate(ndl + 0.12)), dayMask);
            earth = lerp(earth, cloudLit, clouds * 0.64);
            earth += lerp(float3(1.0, 0.58, 0.16), float3(1.0, 0.92, 0.64), cities) * cities * nightVis * (1.0 - clouds * 0.45) * 2.15;
        }

        // Polar Aurora Oval Curtains (vivid emerald-to-violet dancing ribbons in Variant 1!)
        float aurStr = isAurora ? 1.15 : 0.18;
        float aurBand = exp(-pow((abs(lat) - 1.17) * 7.4, 2.0));
        float aurPhase = geoFbm3(pSphere * 6.5 + float3(0.0, t * 0.18, t * 0.12));
        float curtain = pow(0.5 + 0.5 * sin(lon * 11.0 + t * 1.4 + aurPhase * 5.2), 2.2);
        float3 aurCol = lerp(float3(0.10, 0.98, 0.62), float3(0.52, 0.28, 1.0), smoothstep(0.45, 0.82, aurPhase));
        earth += aurCol * aurBand * curtain * nightVis * aurStr;

        // Physically accurate Rayleigh sapphire atmospheric limb scattering
        float fresnel = pow(1.0 - z, 3.2);
        float3 rimCol = isAurora ? float3(0.18, 0.92, 0.76) : float3(0.18, 0.58, 1.0);
        earth += rimCol * fresnel * (0.24 + 0.96 * saturate(ndl + 0.32));
        // Delicate warm rim whisper right on the terminator edge
        earth += float3(0.95, 0.48, 0.22) * pow(1.0 - z, 4.5) * twilight * 0.35;

        float globeAA = 1.0 - smoothstep(gRad - pxSize, gRad + pxSize, r);
        col = lerp(col, earth, globeAA);
    }

    // 2. Inclined Low-Earth Orbit ISS Satellite with tiny solar-panel glint!
    float issA = uResTime.z * 0.20;
    float3 iss3 = float3(cos(issA) * 0.435, sin(issA * 1.3) * 0.21, sin(issA) * 0.435);
    if (iss3.z > 0.0 || r > gRad) {
        float dIss = length(p - iss3.xy);
        col += float3(0.88, 0.96, 1.0) * (exp(-dIss * dIss * 34000.0) + exp(-dIss * dIss * 2800.0) * 0.24);
    }

    // 3. Synchronized Glowing Beacons for All 24 Clickable World Cities (`GEO_CITIES_24`)!
    float cLat[24] = {
        40.71, 34.05, 41.88, 19.43, -23.55, -34.60, 51.51, 48.86, 41.90, 59.33, 41.01, 30.04,
         6.52,-26.20, 25.20, 19.08,  28.61,  13.76,  1.35, 39.90, 31.23, 37.57, 35.68,-33.87
    };
    float cLon[24] = {
        -74.01,-118.24,-87.63,-99.13,-46.63,-58.38, -0.13,  2.35, 12.50, 18.07, 28.98, 31.24,
          3.38,  28.05, 55.27, 72.88, 77.21,100.50,103.82,116.41,121.47,126.98,139.69,151.21
    };
    float2 mP = (uMouse.xy - 0.5) * float2(aspect, 1.0);
    [loop]
    for (int ci = 0; ci < 24; ci++) {
        float lr = cLat[ci] * (PI / 180.0);
        float lo = cLon[ci] * (PI / 180.0) + rotLon;
        float cx0 = cos(lr) * sin(lo);
        float cy0 = -sin(lr);
        float cz0 = cos(lr) * cos(lo);
        float cy = cy0 * ct - cz0 * st;
        float cz = cy0 * st + cz0 * ct;
        if (cz > 0.10) {
            float2 cp2 = float2(cx0, cy) * gRad;
            float d = length(p - cp2);
            float hov = smoothstep(0.048, 0.012, length(mP - cp2)) * mouseW;
            float sel = (abs(uInteract.z - (float)(ci + 1)) < 0.25) ? 1.0 : 0.0;
            float pulseR = exp(-pow((d - frac(t * 0.42 + (float)ci * 0.11) * 0.018) * 520.0, 2.0)) * saturate(hov * 0.8 + sel * 1.0);
            float pin = exp(-d * d * 120000.0) * 0.72 + exp(-d * d * 16000.0) * (0.14 + hov * 0.65 + sel * 0.85) + pulseR;
            col += lerp(float3(1.0, 0.86, 0.46), float3(0.36, 0.94, 1.0), saturate(hov + sel)) * pin * smoothstep(0.12, 0.34, cz);
        }
    }

    // ACES Filmic cinema grade before compositing crisp UI overlay
    col = geoAcesFilmic(col * 1.06);

    // Widescreen 4K WGS84 World Clock Modal (`1320x800`, 1.65:1)
    float focusMix = saturate(uInteract.w);
    [branch]
    if (focusMix > 0.004) {
        col *= lerp(1.0, 0.26, focusMix);
        float2 center = uInteract.xy;
        float halfH = lerp(0.06, 0.26, focusMix);
        float halfW = halfH * 1.65 / max(aspect, 0.5);
        float2 local = (uv - center) / float2(halfW, halfH);
        float2 cardUv = local * 0.5 + 0.5;
        float2 qBox = abs(local) - float2(0.92, 0.90);
        float roundD = max(length(max(qBox, 0.0)) - 0.06, 0.0);
        col *= (1.0 - exp(-roundD * roundD * 22.0) * focusMix * 0.72);
        if (cardUv.x >= 0.0 && cardUv.x <= 1.0 && cardUv.y >= 0.0 && cardUv.y <= 1.0) {
            float4 ov = tOverlay.Sample(sClamp, cardUv);
            col = lerp(col, pow(max(ov.rgb, 0.0), 2.2), ov.a * focusMix);
        }
    }

    float3 srgb = pow(saturate(col), 1.0 / 2.2);
    float dither = (hash12(inp.pos.xy) - 0.5) / 255.0;
    return float4(saturate(srgb + dither), 1.0);
}
"#;
